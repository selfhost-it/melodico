import type { Locator, Page } from '@playwright/test';
import { newUser } from './accounts';
import { deezerOn, fakeDeezer, fakeMatch, fakePreview, found, pickEntry } from './deezer-fake';
import { checkA11y, expect, test } from './fixtures';

// "Cerca metadati" in the menu of an album of the Albums page, in the grid, in the list, by a right
// click and by a long press, against a fake Deezer (tests/deezer-fake.ts). The albums of the edge
// library have no cover: the head of a menu answers 404, and the browser reports it.
test.use({ locale: 'it-IT', expectedErrors: [/status of 404/] });

type Album = { id: number; title: string };

/** The Albums page in `view` as a new user of `role`; returns the first album of the list. */
async function open(
  page: Page,
  browserName: string,
  view: 'grid' | 'list',
  role: 'admin' | 'user' | 'listener' = 'admin'
): Promise<Album> {
  await newUser(page, `deezer-menus-${browserName}`, role);
  const answer = await page.request.get('/api/albums?limit=1&sort=added');
  const [first] = ((await answer.json()) as { items: Album[] }).items;
  await page.goto(`/albums?view=${view}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
  return first;
}

/** The album searched on Deezer, from the address of each search. */
function searched(page: Page): number[] {
  const ids: number[] = [];
  page.on('request', (request) => {
    const id = /\/api\/albums\/(\d+)\/deezer\/search$/.exec(request.url())?.[1];
    if (id) ids.push(Number(id));
  });
  return ids;
}

/** Opens "Altre azioni" of `album` from the keyboard, in the card or the row of `scope`. */
async function more(page: Page, scope: Locator, album: Album): Promise<Locator> {
  await scope.hover();
  const button = page.getByRole('button', { name: `Altre azioni per ${album.title}`, exact: true });
  await button.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('menu')).toBeVisible();
  return button;
}

const panel = (page: Page) => page.getByRole('dialog', { name: 'Metadati da Deezer' });

test('the grid: "Cerca metadati" searches that album, and Esc goes back to its menu', async ({
  page,
  browserName
}) => {
  await fakeDeezer(page, found);
  const ids = searched(page);
  const album = await open(page, browserName, 'grid');
  const card = page.locator(`.album[data-album="${album.id}"]`);
  const button = await more(page, card, album);
  // "Aggiungi a playlist" stays, and says that the album goes in whole.
  await expect(page.getByRole('menuitem', { name: /Aggiungi a playlist/ })).toContainText(
    'Aggiunge tutti i brani'
  );
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  expect(ids).toEqual([album.id]);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(panel(page)).toBeHidden();
  await expect(button).toBeFocused();

  // The right click opens the same menu, with the same entry.
  await card.getByRole('link', { name: album.title, exact: true }).click({ button: 'right' });
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  expect(ids).toEqual([album.id, album.id]);
});

test('after the import the grid loads its albums again', async ({ page, browserName }) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  await fakeMatch(page, { same: true });
  const album = await open(page, browserName, 'grid');
  await more(page, page.locator(`.album[data-album="${album.id}"]`), album);
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  await panel(page).getByRole('button', { name: 'Continua', exact: true }).click();
  const importNow = panel(page).getByRole('button', { name: 'Importa metadati e copertina' });
  // The list asks the server again, so the card shows the new title and cover without a reload.
  const reloaded = page.waitForRequest(
    (r) => r.method() === 'GET' && /\/api\/albums\?/.test(r.url())
  );
  await importNow.click();
  await expect(panel(page)).toBeHidden();
  await reloaded;
});

test('"Annulla" restores the album imported, not the next one of the panel', async ({
  page,
  browserName
}) => {
  await fakeDeezer(page, found);
  await fakePreview(page);
  await fakeMatch(page, { same: true });
  const restored: number[] = [];
  await page.route('**/api/albums/*/deezer/restore', async (route) => {
    restored.push(Number(/\/api\/albums\/(\d+)\//.exec(route.request().url())?.[1]));
    await route.fulfill({ status: 204 });
  });
  const first = await open(page, browserName, 'grid');
  const answer = await page.request.get('/api/albums?limit=2&sort=added');
  const second = ((await answer.json()) as { items: Album[] }).items[1];
  await more(page, page.locator(`.album[data-album="${first.id}"]`), first);
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  await panel(page).getByRole('button', { name: 'Continua', exact: true }).click();
  await panel(page).getByRole('button', { name: 'Importa metadati e copertina' }).click();
  await expect(panel(page)).toBeHidden();
  // While the toast stays, the panel opens for another album and closes.
  await more(page, page.locator(`.album[data-album="${second.id}"]`), second);
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  await page.keyboard.press('Escape');
  await expect(panel(page)).toBeHidden();
  await page.getByRole('button', { name: 'Annulla', exact: true }).click();
  await expect(page.getByText('Importazione da Deezer annullata')).toBeVisible();
  expect(restored).toEqual([first.id]);
});

test('the list: the menu of a row has "Cerca metadati" too', async ({ page, browserName }) => {
  await fakeDeezer(page, found);
  const ids = searched(page);
  const album = await open(page, browserName, 'list');
  // The pointer over its title arms the row: the favorite and the menu come.
  const title = page.getByRole('table').getByRole('link', { name: album.title, exact: true });
  const button = await more(page, title, album);
  await pickEntry(page, 'Cerca metadati');
  await expect(panel(page).getByRole('radio')).toHaveCount(3);
  expect(ids).toEqual([album.id]);
  await page.keyboard.press('Escape');
  await expect(button).toBeFocused();
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('a long press opens the menu, and the panel stays inside the screen', async ({
    page,
    browserName
  }) => {
    await fakeDeezer(page, found);
    const album = await open(page, browserName, 'grid');
    const cover = page.locator(`[data-album="${album.id}"] a[aria-hidden="true"]`).first();
    const box = (await cover.boundingBox())!;
    const at = { clientX: box.x + box.width / 2, clientY: box.y + box.height / 2 };
    await cover.dispatchEvent('pointerdown', { pointerType: 'touch', isPrimary: true, ...at });
    await pickEntry(page, 'Cerca metadati');
    await expect(panel(page).getByRole('radio')).toHaveCount(3);
    const dialog = (await panel(page).boundingBox())!;
    expect(dialog.x).toBeGreaterThanOrEqual(0);
    expect(dialog.x + dialog.width).toBeLessThanOrEqual(390);
    await checkA11y(page);
  });
});

for (const [who, role, on] of [
  ['with Deezer off', 'admin', false],
  ['for a user', 'user', true],
  ['for a listener', 'listener', true]
] as const) {
  test(`${who} the menu of an album has no "Cerca metadati"`, async ({ page, browserName }) => {
    await deezerOn(page, on);
    const album = await open(page, browserName, 'grid', role);
    await more(page, page.locator(`.album[data-album="${album.id}"]`), album);
    await expect(page.getByRole('menuitem', { name: 'Aggiungi alla coda' })).toBeVisible();
    await expect(page.getByRole('menuitem', { name: 'Cerca metadati' })).toHaveCount(0);
  });
}
