import type { Page } from '@playwright/test';
import { checkA11y, expect, test } from './fixtures';
import { english, refusal, start, waiting } from './setup-steps';

// "Browse" at step 2 of the setup: the subfolders of the folders of the configuration, read only.
test.use({ locale: 'it-IT' });

const music = { path: '/srv/media/musica', state: 'readable' } as const;
const audiobooks = { path: '/srv/media/audiolibri', state: 'readable' } as const;

const long = 'Antologia_delle_registrazioni_dal_vivo_senza_spazi_nel_nome_1959-1975';
const tree: Record<string, string[]> = {
  'music:': ['Miles Davis', 'Nina Simone', long],
  'music:Miles Davis': ['Kind of Blue'],
  'music:Miles Davis/Kind of Blue': [],
  'music:Nina Simone': ['Pastel Blues'],
  'audiobooks:': ['Italo Calvino']
};

/** A server that answers for `tree`; the bodies it got. */
async function browsing(page: Page) {
  const sent: unknown[] = [];
  await waiting(page, { music_dir: music, audiobooks_dir: audiobooks });
  await page.route('**/api/setup/folders', (route) => {
    const body = route.request().postDataJSON();
    sent.push(body);
    return route.fulfill({
      json: { folders: tree[`${body.root}:${body.path}`], more: false }
    });
  });
  return sent;
}

const card = (page: Page, name: string) => page.getByRole('region', { name });
const browse = (page: Page, name = 'Musica') =>
  card(page, name).getByRole('button', { name: 'Sfoglia' });

test('goes down the folders and up again', async ({ page }) => {
  const sent = await browsing(page);
  await start(page);
  await browse(page).click();
  const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
  await expect(popover.getByRole('listitem')).toHaveText(['Miles Davis', 'Nina Simone', long]);
  await expect(popover.getByRole('button', { name: 'Su', exact: true })).toBeHidden();
  await checkA11y(page);

  await popover.getByRole('button', { name: 'Miles Davis' }).click();
  await expect(popover.getByText('/srv/media/musica/Miles Davis', { exact: true })).toBeFocused();
  await popover.getByRole('button', { name: 'Kind of Blue' }).click();
  await expect(popover.getByText('Nessuna sottocartella')).toBeVisible();
  await checkA11y(page);
  await popover.getByRole('button', { name: 'Su', exact: true }).click();
  await expect(popover.getByRole('listitem')).toHaveText(['Kind of Blue']);
  expect(sent).toEqual(
    ['', 'Miles Davis', 'Miles Davis/Kind of Blue', 'Miles Davis'].map((path) => ({
      code: 'ABCD-EFGH',
      root: 'music',
      path
    }))
  );

  // Closed and opened again, it starts from the folder of the configuration.
  await page.keyboard.press('Escape');
  await expect(popover).toBeHidden();
  await browse(page, 'Audiolibri').click();
  await expect(
    page.getByRole('dialog', { name: 'Cartelle in /srv/media/audiolibri' }).getByRole('listitem')
  ).toHaveText(['Italo Calvino']);
});

test('a slow folder holds up neither another one nor a new opening', async ({ page }) => {
  await browsing(page);
  // The folder of Miles Davis never answers.
  await page.route('**/api/setup/folders', (route) =>
    route.request().postDataJSON().path === 'Miles Davis' ? undefined : route.fallback()
  );
  await start(page);
  await browse(page).click();
  const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
  const slow = popover.getByRole('button', { name: 'Miles Davis' });
  await slow.click();
  await popover.getByRole('button', { name: 'Nina Simone' }).click();
  await expect(popover.getByText('/srv/media/musica/Nina Simone', { exact: true })).toBeFocused();
  await popover.getByRole('button', { name: 'Su', exact: true }).click();

  await slow.click();
  await page.keyboard.press('Escape');
  await expect(popover).toBeHidden();
  await browse(page).click();
  await expect(popover.getByText('/srv/media/musica', { exact: true })).toBeFocused();
  await expect(popover.getByRole('listitem')).toHaveCount(3);
});

test('a folder opens at the top of its list', async ({ page }) => {
  await waiting(page, { music_dir: music, audiobooks_dir: null });
  await page.route('**/api/setup/folders', (route) => {
    const kind = route.request().postDataJSON().path ? 'Album' : 'Artista';
    const folders = Array.from({ length: 30 }, (_, i) => `${kind} ${i + 1}`);
    return route.fulfill({ json: { folders, more: false } });
  });
  await start(page);
  await browse(page).click();
  const list = page.getByRole('dialog').getByRole('list');
  await list.getByRole('button', { name: 'Artista 30' }).scrollIntoViewIfNeeded();
  expect(await list.evaluate((ul) => ul.scrollTop)).toBeGreaterThan(0);
  await list.getByRole('button', { name: 'Artista 30' }).click();
  await expect(list.getByRole('listitem').first()).toHaveText('Album 1');
  expect(await list.evaluate((ul) => ul.scrollTop)).toBe(0);
});

test('works from the keyboard', async ({ page }) => {
  await browsing(page);
  await start(page);
  await browse(page).focus();
  await page.keyboard.press('Enter');
  const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
  await expect(popover.getByText('/srv/media/musica', { exact: true })).toBeFocused();
  await page.keyboard.press('Tab');
  await expect(popover.getByRole('button', { name: 'Miles Davis' })).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(popover.getByText('/srv/media/musica/Miles Davis', { exact: true })).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(popover).toBeHidden();
  await expect(browse(page)).toBeFocused();
});

test('is there only for a folder the server can read', async ({ page }) => {
  await waiting(page, {
    music_dir: music,
    audiobooks_dir: { path: '/srv/media/audiolibri', state: 'not_found' }
  });
  await start(page);
  await expect(browse(page)).toBeVisible();
  await expect(browse(page, 'Audiolibri')).toHaveCount(0);
});

test('tells when there are more folders, in English', async ({ page }) => {
  await waiting(page, { music_dir: music, audiobooks_dir: null });
  await page.route('**/api/setup/folders', (route) =>
    route.fulfill({
      json: { folders: Array.from({ length: 500 }, (_, i) => `Artist ${i}`), more: true }
    })
  );
  await page.goto('/setup');
  await english(page);
  await page.getByLabel('Setup code').fill('ABCD-EFGH');
  await page.getByRole('button', { name: 'Start' }).click();
  await page.getByRole('button', { name: 'Browse' }).click();
  const popover = page.getByRole('dialog', { name: 'Folders in /srv/media/musica' });
  await expect(popover.getByText('Only the first 500 folders are shown.')).toBeVisible();
  await checkA11y(page);
});

test.describe('with errors', () => {
  test.use({ expectedErrors: [/status of (401|422)/] });

  test('a folder the server cannot read keeps the list before it', async ({ page }) => {
    await browsing(page);
    await start(page);
    await browse(page).click();
    const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
    await expect(popover.getByRole('listitem')).toHaveCount(3);
    await page.route('**/api/setup/folders', (route) =>
      route.fulfill(refusal(422, 'folder_unreadable'))
    );
    await popover.getByRole('button', { name: 'Nina Simone' }).click();
    await expect(popover.getByRole('alert')).toContainText('Il server non può leggere la cartella');
    await expect(popover.getByRole('listitem')).toHaveCount(3);
    await checkA11y(page);
  });

  test('after a restart of the server, goes back to the code', async ({ page }) => {
    await browsing(page);
    await start(page);
    await browse(page).click();
    const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
    await expect(popover.getByRole('listitem')).toHaveCount(3);
    await page.route('**/api/setup/folders', (route) =>
      route.fulfill(refusal(401, 'invalid_setup_code'))
    );
    await popover.getByRole('button', { name: 'Nina Simone' }).click();
    await expect(page.getByRole('alert')).toHaveText(
      'Il codice di setup è cambiato perché il server si è riavviato. Copia il nuovo codice dal log.'
    );
    await expect(popover).toBeHidden();
    await expect(page.getByRole('heading', { level: 1 })).toBeFocused();
    await expect(page.getByLabel('Codice di setup')).toHaveValue('');
    await checkA11y(page);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('fits the screen', async ({ page }) => {
    await browsing(page);
    await start(page);
    await browse(page).click();
    const popover = page.getByRole('dialog', { name: 'Cartelle in /srv/media/musica' });
    await expect(popover.getByRole('button', { name: long })).toBeVisible();
    const box = (await popover.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(
      390
    );
    // A long name wraps: the list does not scroll sideways.
    const list = popover.getByRole('list');
    expect(await list.evaluate((ul) => ul.scrollWidth - ul.clientWidth)).toBe(0);
    await checkA11y(page);
  });
});
