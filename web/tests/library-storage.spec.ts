import type { components } from '../src/lib/api/schema';
import { checkA11y, expect, signIn, test } from './fixtures';
import { issue, list } from './issues';
import { choose, setup } from './storage';

test('music and books save together, only explicit folder choices start a test', async ({
  page
}) => {
  const { changes, probes } = await setup(page);
  const storage = page.getByRole('region', { name: 'Data storage' });
  const music = storage.getByRole('region', { name: 'Music' });
  const save = storage.getByRole('button', { name: 'Save settings' });
  await expect(storage.getByRole('combobox')).toHaveCount(7);
  await expect(save).toBeDisabled();
  await expect(music.getByRole('combobox', { name: /Covers/ })).toHaveAccessibleDescription(
    /Album covers/
  );
  await choose(page, 'Metadata · Music Database', 'Music folder');
  await expect(music.locator('time')).toHaveAttribute('datetime', new Date(21000).toISOString());
  await choose(page, 'Covers · Music Database', 'Music folder');
  await expect(music.locator('time')).toHaveAttribute('datetime', new Date(22000).toISOString());
  await choose(page, 'Metadata · Audiobooks Database', 'Audiobooks folder');
  await expect(save).toBeEnabled();
  await save.press('Enter');
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('button', { name: 'Cancel' })).toBeFocused();
  await expect(dialog.getByRole('rowheader')).toHaveText([
    'Music · Metadata',
    'Music · Covers',
    'Audiobooks · Metadata'
  ]);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(save).toBeFocused();
  expect(changes).toEqual([]);
  await save.press('Enter');
  await expect(dialog.getByRole('radio', { name: 'New data only' })).toBeChecked();
  await dialog.getByRole('button', { name: 'Save settings' }).press('Enter');
  await expect(save).toBeDisabled();
  await expect(dialog).toHaveCount(0);
  expect(changes).toEqual([
    {
      storage: { music: { metadata: 'album', covers: 'album' }, audiobooks: { metadata: 'album' } }
    }
  ]);
  await page.reload();
  await expect(music.getByRole('combobox', { name: /Music folder/ })).toHaveCount(2);
  await expect(music.getByRole('combobox', { name: 'Lyrics · Music Database' })).toBeVisible();
  await expect(
    storage.getByRole('combobox', { name: 'Metadata · Audiobooks Audiobooks folder' })
  ).toBeVisible();
  await choose(page, 'Covers · Music Music folder', 'Database');
  await expect(music.getByText(/Existing files stay/)).toBeVisible();
  await save.press('Enter');
  await expect(page.getByText('Settings saved.')).toBeVisible();
  expect(changes[1]).toEqual({ storage: { music: { covers: 'data' } } });
  expect(probes).toEqual(['music select', 'music select', 'audiobooks select']);
  await expect(
    music.getByRole('combobox', { name: 'Metadata · Music Music folder' })
  ).toBeVisible();
  await expect(music.getByRole('combobox', { name: 'Lyrics · Music Database' })).toBeVisible();
  await checkA11y(page);
});

test.describe('Italian, read-only on a phone', () => {
  test.use({
    locale: 'it-IT',
    viewport: { width: 390, height: 844 },
    expectedErrors: [/status of 422/]
  });
  test('a failed mixed save keeps the draft and the chosen folder', async ({ page }) => {
    const { changes, probes } = await setup(page, true);
    const music = page.getByRole('region', { name: 'Musica', exact: true });
    const save = page.locator('#storage').getByRole('button', { name: 'Salva impostazioni' });
    await expect(music.getByText(/Nessun dato va/)).toBeVisible();
    await expect(
      music.getByRole('combobox', { name: /Profili degli artisti/ })
    ).toHaveAccessibleDescription(
      /Esporta anche quelli esistenti.*artist\.id.*Se manca.*Copia anche la cartella nascosta/
    );
    await expect(
      music.getByRole('combobox', { name: /Foto degli artisti/ })
    ).toHaveAccessibleDescription(/Una sola copia per artista.*melodico\/artists/);
    await checkA11y(page);
    await choose(page, 'Copertine · Musica Database', 'Cartella della musica');
    await save.click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByText(/non è scrivibile/)).toBeVisible();
    await expect(
      dialog.getByRole('radio', { name: 'Esporta anche quelli esistenti' })
    ).toBeDisabled();
    await dialog.getByRole('button', { name: 'Salva impostazioni' }).click();
    await expect(save).toBeDisabled();
    await expect(dialog).toHaveCount(0);
    await choose(page, 'Copertine · Musica Cartella della musica', 'Database');
    await choose(page, 'Testi · Musica Database', 'Cartella della musica');
    await page.route(
      '**/api/admin/settings',
      (route) =>
        route.fulfill({
          status: 422,
          json: { error: { code: 'invalid_request', message: 'invalid' } }
        }),
      { times: 1 }
    );
    await save.click();
    await expect(dialog.getByRole('rowheader')).toHaveText(['Musica · Testi']);
    const confirm = dialog.getByRole('button', { name: 'Salva impostazioni' });
    await confirm.click();
    await expect(
      dialog.getByRole('alert').filter({ hasText: 'Non è stato possibile salvare.' })
    ).toBeVisible();
    await checkA11y(page);
    await confirm.click();
    await expect(dialog).toHaveCount(0);
    expect(changes[1]).toEqual({ storage: { music: { covers: 'data', lyrics: 'album' } } });
    expect(probes).toEqual(['music select', 'music select']);
    await page.reload();
    await expect(
      music.getByRole('combobox', { name: 'Testi · Musica Cartella della musica' })
    ).toBeVisible();
    await expect(music.getByText(/I nuovi dati aspettano/)).toBeVisible();
    await page.getByRole('tab', { name: 'AI e servizi' }).click();
    const lyrics = page.getByRole('region', { name: 'Testi delle canzoni' });
    await expect(lyrics.getByRole('combobox', { name: 'LRCLIB Disattivato' })).toBeVisible();
    await expect(lyrics.getByText('Cartella della musica', { exact: true })).toBeVisible();
  });
});

test('export, stop and resume the same approved work, including a full disk and partial results', async ({
  page
}) => {
  const job: components['schemas']['TransferStatus'] = {
    id: 7,
    state: 'running',
    total: 4,
    written: 1,
    kept: 1,
    failed: 0,
    finished_at: null,
    full: false
  };
  const controls: components['schemas']['TransferControl'][] = [];
  let started = false;
  await page.route('**/api/admin/library/transfer', async (route) => {
    if (route.request().method() === 'POST') {
      const command: components['schemas']['TransferControl'] = route.request().postDataJSON();
      controls.push(command);
      if (command.action === 'stop') job.state = 'cancelled';
      else if (job.id === 7) Object.assign(job, { id: 8, state: 'failed', full: true });
      else
        Object.assign(job, {
          id: 9,
          state: 'done',
          full: false,
          written: 2,
          failed: 1,
          finished_at: 1250
        });
      await route.fulfill({ status: 204 });
    } else await route.fulfill({ json: { last: started ? job : null } });
  });
  const { changes, reports } = await setup(page);
  const storage = page.locator('#storage');
  await choose(page, 'Metadata · Music Database', 'Music folder');
  await storage.getByRole('button', { name: 'Save settings' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('rowheader')).toHaveText('Music · Metadata');
  await expect(dialog.getByText('about 1 MB')).toHaveCount(2);
  await expect(dialog.getByText('Already here: 1')).toBeVisible();
  await dialog.getByRole('radio', { name: 'Export existing data too' }).check();
  await checkA11y(page);
  started = true;
  await dialog.getByRole('button', { name: 'Save and export' }).click();
  await expect(storage.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '2');
  expect(changes).toEqual([{ storage: { music: { metadata: 'album' } }, export_existing: true }]);
  await page.reload();
  await expect(storage.getByText('Exporting · 2 of 4')).toBeVisible();
  await checkA11y(page);
  await storage.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(storage.getByText('Export stopped · 2 of 4')).toBeVisible();
  await storage.getByRole('button', { name: 'Resume' }).click();
  await expect(storage.getByText(/disk full/)).toBeVisible();
  reports[0].saves = { done: 2, pending: 1, conflicts: 1 };
  await storage.getByRole('button', { name: 'Resume' }).click();
  await expect(storage.getByText(/Export finished with errors/)).toBeVisible();
  await expect(
    storage.getByText('Written: 2 · Already there, left untouched: 1 · Failed: 1')
  ).toBeVisible();
  await expect(storage.getByRole('link', { name: 'Show details', exact: true })).toHaveAttribute(
    'href',
    /library#sync-problems$/
  );
  expect(controls).toEqual([
    { job_id: 7, action: 'stop' },
    { job_id: 7, action: 'resume' },
    { job_id: 8, action: 'resume' }
  ]);
  // A fast resume can finish between two polls. Refresh the counts immediately.
  await expect(storage.getByText('Completed: 2 · Pending: 1 · In conflict: 1')).toBeVisible();
  await page.reload();
  await expect(storage.getByText('Completed: 2 · Pending: 1 · In conflict: 1')).toBeVisible();
  reports[0].retried = { done: 1, pending: 0, conflicts: 0 };
  reports[0].saves.pending = 0;
  await storage.getByRole('button', { name: 'Check again · Music' }).click();
  await expect(
    storage.getByText('Pending saves retried. Completed: 1 · No access: 0 · In conflict: 0')
  ).toBeVisible();
  await checkA11y(page);
});

test.describe('preview unavailable', () => {
  test.use({ expectedErrors: [/status of 500/] });
  test('counting failure disables save and retry with no local data saves directly', async ({
    page
  }) => {
    const { changes } = await setup(page);
    const preview = '**/api/admin/library/transfer/preview';
    await page.route(preview, (route) => route.fulfill({ json: [] }));
    await page.route(
      preview,
      (route) =>
        route.fulfill({ status: 500, json: { error: { code: 'internal', message: 'failed' } } }),
      { times: 1 }
    );
    await choose(page, 'Lyrics · Music Database', 'Music folder');
    await page.locator('#storage').getByRole('button', { name: 'Save settings' }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog.getByRole('alert')).toHaveText('Counting failed.');
    await expect(dialog.getByRole('button', { name: 'Save settings' })).toBeDisabled();
    expect(changes).toEqual([]);
    await dialog.getByRole('button', { name: 'Try again' }).click();
    await expect(dialog).toHaveCount(0);
    expect(changes).toEqual([{ storage: { music: { lyrics: 'album' } } }]);
  });
});

test('only configured folders show choices and checking books keeps both drafts', async ({
  page
}) => {
  const { probes, reports } = await setup(page);
  const storage = page.locator('#storage');
  const music = storage.getByRole('region', { name: 'Music', exact: true });
  const books = storage.getByRole('region', { name: 'Audiobooks', exact: true });
  await expect(storage.getByRole('combobox')).toHaveCount(7);
  reports[0].preliminary.access = 'unconfigured';
  reports[1].preliminary.access = 'unreachable';
  reports[1].preliminary.reason = 'missing';
  await page.reload();
  await expect(books.getByText('Unavailable', { exact: true }).first()).toBeVisible();
  await expect(storage.getByRole('combobox')).toHaveCount(2);
  await expect(storage.getByRole('combobox', { name: /Lyrics/ })).toHaveCount(0);
  await checkA11y(page);
  reports[0].preliminary.access = 'appears_writable';
  reports[1].preliminary.access = 'unconfigured';
  await page.reload();
  await expect(books).toHaveCount(0);
  await expect(storage.getByRole('combobox')).toHaveCount(5);
  reports[1].preliminary.access = 'read_only';
  reports[1].preliminary.reason = 'read_only_mount';
  await page.reload();
  await expect(books.getByText('Read-only', { exact: true })).toBeVisible();
  await choose(page, 'Metadata · Music Database', 'Music folder');
  await choose(page, 'Covers · Audiobooks Database', 'Audiobooks folder');
  await expect(music.locator('time')).toHaveAttribute('datetime', new Date(21000).toISOString());
  await expect(books.locator('time')).toHaveAttribute('datetime', new Date(22000).toISOString());
  reports[1].preliminary.access = 'appears_writable';
  reports[1].preliminary.reason = null;
  await books.getByRole('button', { name: 'Check again · Audiobooks' }).click();
  await expect(books.getByText('Writable', { exact: true })).toBeVisible();
  await expect(music.locator('time')).toHaveAttribute('datetime', new Date(21000).toISOString());
  await expect(storage.getByRole('combobox', { name: /folder/ })).toHaveCount(2);
  expect(probes).toEqual(['music select', 'audiobooks select', 'audiobooks recheck']);
  await checkA11y(page);
});

test('artist files can be exported independently of album covers and metadata', async ({
  page
}) => {
  const { changes } = await setup(page);
  const storage = page.locator('#storage');
  const save = storage.getByRole('button', { name: 'Save settings' });
  await choose(page, 'Artist profiles · Music Database', 'Music folder');
  await choose(page, 'Artist photos · Music Database', 'Music folder');
  await expect(
    storage.getByRole('combobox', { name: /Artist profiles/ })
  ).toHaveAccessibleDescription(
    /artist.json.*One copy per artist.*Metadata.*artist\.id.*If missing.*Copy the hidden .melodico\/artists/
  );
  await expect(
    storage.getByRole('combobox', { name: /Artist photos/ })
  ).toHaveAccessibleDescription(/artist.jpg.*Existing files in albums stay in place/);
  await save.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('rowheader')).toHaveText([
    'Music · Artist profiles',
    'Music · Artist photos'
  ]);
  await dialog.getByRole('radio', { name: 'Export existing data too' }).check();
  await checkA11y(page);
  await dialog.getByRole('button', { name: 'Save and export' }).click();
  await expect(save).toBeDisabled();
  await expect(dialog).toHaveCount(0);
  expect(changes).toEqual([
    {
      storage: { music: { artist_metadata: 'album', artist_photos: 'album' } },
      export_existing: true
    }
  ]);
  await choose(page, 'Artist photos · Music Music folder', 'Database');
  await save.click();
  await expect(save).toBeDisabled();
  expect(changes[1]).toEqual({ storage: { music: { artist_photos: 'data' } } });
  await page.reload();
  await expect(storage.getByRole('combobox', { name: /Music folder/ })).toHaveAccessibleName(
    'Artist profiles · Music Music folder'
  );
});

test('shared artist files have their own alerts and never open album comparisons', async ({
  page
}) => {
  await signIn(page);
  const folder = '.melodico/artists/08d63c99-8984-450c-9219-f1060e774fff';
  await list(page, [
    {
      ...issue(1, 'shared_profile', 'Greatest Hits'),
      creator: 'North',
      folder,
      detail: 'artist.json'
    },
    {
      ...issue(3, 'shared_profile', 'Greatest Hits'),
      creator: 'South',
      folder: '.melodico/artists/5f92c099-a98a-450c-9219-f1060e774fff',
      detail: 'artist.json'
    },
    { ...issue(4, 'artist_profile', 'Greatest Hits'), creator: 'East' },
    {
      ...issue(2, 'shared_photo', 'Greatest Hits'),
      creator: 'North',
      folder,
      detail: 'artist.jpg',
      category: 'covers',
      reason: 'permission_denied'
    }
  ]);
  await page.goto('/settings/library#sync-problems');
  const section = page.locator('#sync-problems');
  await expect(section.getByText('Check the shared artist profile')).toHaveCount(2);
  await expect(section.getByText('Check the shared artist photo')).toBeVisible();
  await expect(section.getByText(folder)).toHaveCount(2);
  await expect(section.getByText(/Save pending · permission denied/)).toBeVisible();
  await expect(section.getByText('Profiles in album folders')).toBeVisible();
  await expect(section.getByText(/Greatest Hits/)).toHaveCount(0);
  for (const artist of [
    'North · artist.json',
    'South · artist.json',
    'North · artist.jpg',
    'East'
  ]) {
    await expect(
      section.getByRole('button', { name: 'Check again · ' + artist, exact: true })
    ).toBeVisible();
    await expect(
      section.getByRole('button', {
        name: 'Ignore the alert for every administrator · ' + artist,
        exact: true
      })
    ).toBeVisible();
  }
  await expect(section.getByRole('button', { name: /Compare and choose/ })).toHaveCount(0);
  await checkA11y(page);
});
