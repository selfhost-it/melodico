import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, serverInfo, signIn, test } from './fixtures';
import { trackId } from './library';

// The Folders card on the edge library of the test server (tests/server.sh):
// "Pittori" holds an album per subfolder, "Senza tag" six files without tags.
// The synthetic albums without artwork return 404 for their covers.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

test('a server without an audiobook directory offers only music folders', async ({ page }) => {
  await signIn(page);
  const info = await (await page.request.get('/api/server/info')).json();
  await serverInfo(page, {
    features: { audiobooks: false },
    admin: { ...info.admin, audiobooks_dir: null }
  });
  await page.goto('/settings/library/music');
  await expect(table(page)).toBeVisible();
  await expect(page.locator('main a[href*="/library/audiobooks"]')).toHaveCount(0);
  await page.goto('/settings/library/audiobooks');
  await expect(page.getByRole('heading', { name: 'Cartella non trovata' })).toBeVisible();
});

const table = (page: Page) => page.getByRole('table', { name: 'Contenuto della cartella' });
const row = (page: Page, name: string) =>
  table(page)
    .getByRole('row')
    .filter({ has: page.getByRole('cell').first().getByText(name, { exact: true }) });
const metadata = (page: Page) => page.getByRole('region', { name: 'Metadati' });

/** The value of the field `label` of the "Metadati" panel. */
const field = (page: Page, label: string) =>
  metadata(page)
    .locator('div')
    .filter({ has: page.getByText(label, { exact: true }) })
    .locator('dd');

test('the keyboard goes down to an album, shows the tags of a file and comes back', async ({
  page
}) => {
  await signIn(page);
  await page.goto('/settings/library/music');
  await expect(page.getByRole('heading', { level: 2, name: 'Cartelle' })).toBeVisible();
  const crumbs = page.getByRole('navigation', { name: 'Percorso' });
  await expect(crumbs.getByRole('link', { name: 'music' })).toHaveAttribute('aria-current', 'page');
  await expect(row(page, 'Senza tag').getByText('Senza tag', { exact: true })).toHaveCount(2);
  await expect(row(page, 'Pittori').getByText('Senza tag', { exact: true })).toHaveCount(0);
  await expect(row(page, 'Pittori').getByRole('cell').nth(1)).toHaveText('Cartella');
  await checkA11y(page);

  await table(page).getByRole('link', { name: 'Pittori' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/settings/library/music/Pittori');
  await expect(page.getByRole('heading', { name: 'Pittori', level: 3 })).toBeFocused();
  expect(await page.evaluate(() => scrollY)).toBeGreaterThan(0);
  await expect(row(page, '2020 – Blu').getByRole('cell').nth(1)).toHaveText('Album');
  await table(page).getByRole('link', { name: '2020 – Blu' }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('heading', { level: 3, name: '2020 – Blu' })).toBeVisible();
  await expect(metadata(page)).toContainText('Scegli un file audio');

  // Tab from the album link reaches "Cerca metadati" (Deezer is on), then the files of the table.
  await page.getByRole('link', { name: 'Apri l’album' }).focus();
  await page.keyboard.press('Tab');
  await expect(metadata(page).getByRole('button', { name: 'Cerca metadati' })).toBeFocused();
  await page.keyboard.press('Tab');
  const file = page.getByRole('button', { name: 'Mostra i tag di 01 - Blu.mp3' });
  await expect(file).toBeFocused();
  await page.keyboard.press('Enter');
  await expect(file).toHaveAttribute('aria-pressed', 'true');
  await expect(metadata(page)).toContainText('Tag letti dal file');
  await expect(field(page, 'Titolo')).toHaveText('Blu');
  await expect(field(page, 'Album')).toHaveText('Blu');
  await expect(field(page, 'Artista')).toHaveText('Pittori');
  await expect(field(page, 'Genere')).toHaveText('Ambient');
  await expect(row(page, 'front.webp').getByRole('cell').nth(1)).toHaveText('File WEBP');
  await checkA11y(page);

  await crumbs.getByRole('link', { name: 'Pittori' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL('/settings/library/music/Pittori');
  await crumbs.getByRole('link', { name: 'Cartella superiore' }).focus();
  await page.keyboard.press('Enter');
  await expect(page).toHaveURL(/\/settings\/library\/music\/?$/);
});

test('an untagged file has its badge, and no tags to show', async ({ page }) => {
  await signIn(page);
  await page.goto('/settings/library/music/Senza tag');
  await expect(table(page).getByText('Senza tag', { exact: true })).toHaveCount(6);
  await page.getByRole('button', { name: 'Mostra i tag di 01 - Pioggia.flac' }).click();
  await expect(metadata(page).getByText('Senza tag', { exact: true })).toBeVisible();
  await expect(field(page, 'Titolo')).toHaveText('—');
  await expect(metadata(page)).toContainText('il titolo viene dal nome del file');
  await checkA11y(page);
});

test('"Riproduci" plays the album of the folder, which opens from there', async ({
  page,
  browserName
}) => {
  await newUser(page, `folders-${browserName}`, 'admin');
  await mute(page, browserName === 'firefox');
  const blu = await trackId(page, 'Blu');
  await page.goto('/settings/library/music/Pittori/2020 – Blu');
  const stream = page.waitForRequest((r) => r.url().includes(`/api/tracks/${blu}/stream`));
  await page.getByRole('button', { name: 'Riproduci 2020 – Blu' }).click();
  await stream;
  await page.getByRole('link', { name: 'Apri l’album' }).click();
  await expect(page).toHaveURL(/\/albums\/\d+$/);
});

test('"Riproduci" plays the tracks below a folder that is no album, as a disc folder', async ({
  page,
  browserName
}) => {
  await newUser(page, `folders-disc-${browserName}`, 'admin');
  await mute(page, browserName === 'firefox');
  // The compilation "Estate al mare" has a "Riva" too.
  const riva = await trackId(page, 'Riva', 'Due rive');
  // "CD2" holds the second disc of "Due rive": the album is the folder above.
  await page.goto('/settings/library/music/Lago Nero/2019 – Due rive/CD2');
  await expect(page.getByRole('link', { name: 'Apri l’album' })).toHaveCount(0);
  const stream = page.waitForRequest((r) => r.url().includes(`/api/tracks/${riva}/stream`));
  await page.getByRole('button', { name: 'Riproduci CD2' }).click();
  await stream;
});

test.describe('as in the Folders page', () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  for (const source of ['tree', 'table'] as const) {
    test(`opening a folder low in the ${source} reveals its title below the pinned heading`, async ({
      page
    }) => {
      await signIn(page);
      await page.route(
        (url) => url.pathname === '/api/folders' && !url.searchParams.get('path'),
        async (route) => {
          const response = await route.fetch();
          const listing = await response.json();
          const artists = Array.from({ length: 60 }, (_, i) => ({
            ...listing.entries[0],
            kind: 'folder',
            name: `Artist ${i}`
          }));
          listing.entries.unshift(...artists);
          await route.fulfill({ response, json: listing });
        }
      );
      await page.goto('/settings/library/music');
      const link = page.getByRole(source).getByRole('link', { name: 'Pittori' });
      await link.scrollIntoViewIfNeeded();
      const title = page.locator('#folder-title');
      await expect(title).not.toBeInViewport();
      await link.click();
      await expect(title).toHaveText('Pittori');
      await expect(row(page, '2020 – Blu')).toBeVisible();
      await expect(title).toBeFocused();
      await expect(title).toBeInViewport({ ratio: 1 });
      const pinned = (await page.getByRole('heading', { level: 1 }).boundingBox())!;
      expect((await title.boundingBox())!.y).toBeGreaterThanOrEqual(pinned.y + pinned.height - 1);
      expect(await page.evaluate(() => scrollY)).toBeGreaterThan(0);
      await checkA11y(page);
    });
  }

  test('the tree, the figures and the length of each entry', async ({ page }) => {
    await signIn(page);
    await page.goto('/settings/library/music/Lago Nero');
    const stats = page.locator('dl').filter({ hasText: 'Durata totale' });
    for (const label of ['File audio', 'Spazio dei file', 'Durata totale']) {
      await expect(stats.getByText(label, { exact: true })).toBeVisible();
    }
    await expect(page.getByText(/^\d+ file audio · /)).toBeVisible();
    await expect(table(page).getByRole('columnheader', { name: 'Durata' })).toBeVisible();
    await expect(row(page, '2019 – Due rive').getByRole('cell').nth(2)).toHaveText(/^\d+:\d\d$/);

    const tree = page.getByRole('tree', { name: 'Albero delle cartelle' });
    await expect(tree.getByRole('link', { name: 'Lago Nero' })).toHaveAttribute(
      'aria-current',
      'page'
    );
    await expect(tree.getByRole('link', { name: 'Pittori' })).toBeVisible();
    const sub = tree.getByRole('link', { name: '2019 – Due rive' });
    await expect(sub).toBeVisible();
    await checkA11y(page);
    const close = tree.getByRole('button', { name: 'Chiudi Lago Nero' });
    await expect(close).toHaveAttribute('aria-expanded', 'true');
    await close.click();
    await expect(sub).toHaveCount(0);
    await tree.getByRole('button', { name: 'Apri Pittori' }).click();
    await tree.getByRole('link', { name: '2020 – Blu' }).click();
    await expect(page).toHaveURL('/settings/library/music/Pittori/2020%20%E2%80%93%20Blu');
    await expect(tree.getByRole('link', { name: '2020 – Blu' })).toHaveAttribute(
      'aria-current',
      'page'
    );
  });

  test('"Aggiungi alla coda" adds the tracks below the folder', async ({ page, browserName }) => {
    await newUser(page, `folders-queue-${browserName}`, 'admin');
    await page.goto('/settings/library/music/Pittori/2020 – Blu');
    await page.getByRole('button', { name: 'Aggiungi alla coda: 2020 – Blu' }).click();
    await expect(page.getByText('Aggiunto alla coda: 2020 – Blu')).toBeVisible();
  });

  test('"Riscansiona cartella" scans that folder only', async ({ page }) => {
    await signIn(page);
    // The scan itself is the server's (crates/melodico-server/tests/library.rs): no other test waits.
    let body: unknown;
    await page.route('**/api/library/scan', (route) => {
      if (route.request().method() !== 'POST') return route.fallback();
      body = route.request().postDataJSON();
      return route.fulfill({ status: 202, json: { job_id: 1 } });
    });
    await page.goto('/settings/library/music/Lago Nero');
    await page.getByRole('button', { name: 'Riscansiona cartella' }).click();
    await expect(page.getByText('Scansione di Lago Nero avviata.')).toBeVisible();
    expect(body).toEqual({ folder: 'Lago Nero' });
  });

  test('a toggle of a folder without subfolders hands the focus to its name', async ({ page }) => {
    await signIn(page);
    await page.goto('/settings/library/music/Lago Nero');
    const tree = page.getByRole('tree', { name: 'Albero delle cartelle' });
    await tree.getByRole('button', { name: 'Apri Pittori' }).click();
    const toggle = tree.getByRole('button', { name: 'Apri 2020 – Blu' });
    await toggle.focus();
    await page.keyboard.press('Enter');
    await expect(tree.getByRole('link', { name: '2020 – Blu' })).toBeFocused();
  });

  test.describe('when the server refuses', () => {
    // The browser reports the refused requests.
    test.use({ expectedErrors: [/40[04]|500/] });

    test('a toast says the scan or the tracks failed', async ({ page }) => {
      await signIn(page);
      await page.route('**/api/library/scan', (route) =>
        route.request().method() === 'POST'
          ? route.fulfill({ status: 404, json: { error: { code: 'not_found', message: 'gone' } } })
          : route.fallback()
      );
      await page.route(
        (url) => url.pathname === '/api/tracks',
        (route) => route.fulfill({ status: 500 })
      );
      await page.goto('/settings/library/music/Pittori/2020 – Blu');
      await page.getByRole('button', { name: 'Riscansiona cartella' }).click();
      await expect(
        page.getByText('Non è stato possibile avviare la scansione di 2020 – Blu.')
      ).toBeVisible();
      await page.getByRole('button', { name: 'Aggiungi alla coda: 2020 – Blu' }).click();
      await expect(
        page.getByText('Non è stato possibile leggere i brani di 2020 – Blu.')
      ).toBeVisible();
    });
  });
});

test.describe('a folder out of the music folder', () => {
  // The server refuses the path; the browser reports the answer.
  test.use({ expectedErrors: [/40[04]/] });

  test('shows nothing of the disk', async ({ page }) => {
    await signIn(page);
    for (const path of ['Pittori%2F..%2F..', 'Nessuna']) {
      await page.goto(`/settings/library/music/${path}`);
      await expect(page.getByRole('heading', { name: 'Cartella non trovata' })).toBeVisible();
      await expect(table(page)).toHaveCount(0);
    }
    await checkA11y(page);
  });
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('names break between words, and a file shows its tags', async ({ page }) => {
    await signIn(page);
    await page.goto('/settings/library/music');
    await expect(page.getByRole('tree')).toHaveCount(0);
    const name = row(page, 'Senza tag').getByRole('link', { name: 'Senza tag' });
    // One line: no word broken, no letter per line.
    const line = await name.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight));
    expect((await name.boundingBox())!.height).toBeLessThan(line * 1.5);
    // The table fits; the top bar is not this page's.
    const box = (await table(page).boundingBox())!;
    expect(box.x + box.width).toBeLessThanOrEqual(390);
    await checkA11y(page);

    await page.goto('/settings/library/music/Senza tag');
    const file = page.getByRole('button', { name: 'Mostra i tag di 01 - Pioggia.flac' });
    const fileLine = await file.evaluate((el) => parseFloat(getComputedStyle(el).lineHeight));
    expect((await file.boundingBox())!.height).toBeLessThan(fileLine * 1.5);
    await file.click();
    await expect(metadata(page).getByText('Senza tag', { exact: true })).toBeVisible();
    await checkA11y(page);
  });
});

test('the card starts with the configured roots and opens books with file information', async ({
  page
}) => {
  await signIn(page);
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto('/settings/library');
  await expect(
    page
      .getByRole('navigation', { name: 'Navigazione principale' })
      .getByRole('link', { name: 'Cartelle' })
  ).toHaveCount(0);
  await expect(table(page).getByRole('link')).toHaveText(['music', 'books']);
  await expect(row(page, 'books').getByRole('cell').nth(1)).toHaveText('Cartella');
  await expect(page.getByRole('treeitem', { selected: true })).toHaveAccessibleName('Cartelle');
  await checkA11y(page);
  await table(page).getByRole('link', { name: 'books' }).click();
  await table(page).getByRole('link', { name: 'The Open Road' }).click();
  await expect(page).toHaveURL('/settings/library/audiobooks/The%20Open%20Road');
  await expect(page.getByRole('heading', { level: 3, name: 'The Open Road' })).toBeFocused();
  const file = row(page, '00.mp3');
  await expect(file.getByRole('cell').nth(1)).toHaveText('Audio MP3');
  for (const column of [2, 3, 4]) await expect(file.getByRole('cell').nth(column)).toHaveText(/\d/);
  await checkA11y(page);
  await file.getByRole('link').click();
  await page.getByRole('button', { name: 'Altre azioni per The Open Road' }).click();
  await page.getByRole('menuitem', { name: 'Apri la cartella' }).press('Enter');
  await expect(page).toHaveURL('/settings/library/audiobooks/The%20Open%20Road');
  await expect(table(page).getByRole('link', { name: /\.mp3/ })).toHaveCount(3);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('link', { name: 'Cartella superiore' }).click();
  await expect(page).toHaveURL('/settings/library/audiobooks');
  await page
    .getByRole('navigation', { name: 'Percorso' })
    .getByRole('link', { name: 'Cartelle' })
    .click();
  await expect(page).toHaveURL('/settings/library');
  await checkA11y(page);
});

test('old folder URLs preserve the path and library', async ({ page }) => {
  await signIn(page);
  await page.goto('/folders/Pittori');
  await expect(page).toHaveURL('/settings/library/music/Pittori');
  await expect(row(page, '2020 – Blu')).toBeVisible();
  await page.goto('/folders/The%20Open%20Road?library=audiobooks');
  await expect(page).toHaveURL('/settings/library/audiobooks/The%20Open%20Road');
  await expect(row(page, '00.mp3')).toBeVisible();
});

test('a normal account following a folder URL sees preferences without reading folders', async ({
  page
}) => {
  await newUser(page, 'no-folders');
  const requests: string[] = [];
  page.on('request', (req) => {
    if (req.url().includes('/api/folders')) requests.push(req.url());
  });
  for (const path of [
    '/folders',
    '/settings/library/music',
    '/folders?library=audiobooks',
    '/users'
  ]) {
    await page.goto(path);
    await expect(page).toHaveURL('/settings/preferences');
    await expect(page.getByRole('heading', { name: 'Aspetto' })).toBeVisible();
  }
  expect(requests).toEqual([]);
});
