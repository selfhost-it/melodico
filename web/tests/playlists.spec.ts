import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';

// The list of the playlists and "Nuova playlist" in the sidebar, in Italian.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

/** A manual playlist of the signed-in user; resolves its id. */
async function create(page: Page, name: string, tracks: number[] = []): Promise<number> {
  const made = await page.request.post('/api/playlists', { data: { name }, headers: origin });
  expect(made.status()).toBe(201);
  const id = ((await made.json()) as { id: number }).id;
  if (tracks.length) {
    const added = await page.request.post(`/api/playlists/${id}/tracks`, {
      data: { tracks },
      headers: origin
    });
    expect(added.ok()).toBe(true);
  }
  return id;
}

async function someTracks(page: Page, n: number): Promise<number[]> {
  const found = await page.request.get('/api/search?q=a&types=track&limit=' + n);
  const tracks = ((await found.json()) as { tracks: { id: number }[] }).tracks;
  return tracks.map((t) => t.id);
}

test('the list shows the playlists with their tracks and the cards that create one', async ({
  page
}) => {
  await newUser(page, 'pl-list');
  await create(page, 'Notturni', await someTracks(page, 3));
  await page.goto('/playlists');
  await expect(page.getByRole('heading', { level: 1, name: 'Playlist' })).toBeVisible();
  await expect(page.getByText('Modificate di recente')).toBeVisible();
  await expect(
    page.getByRole('button', { name: /Crea una playlist\s*Scegli tu i brani/ })
  ).toBeVisible();
  await expect(page.getByRole('link', { name: /Crea una playlist smart/ })).toHaveAttribute(
    'href',
    '/playlists/new-smart'
  );
  const card = page
    .getByRole('listitem')
    .filter({ has: page.getByRole('link', { name: 'Notturni' }) });
  await expect(card.getByText(/^3 brani · aggiornata /)).toBeVisible();
  await expect(card.getByRole('button', { name: 'Riproduci Notturni' })).toBeAttached();
  await checkA11y(page);

  await card.getByRole('link', { name: 'Notturni' }).click();
  await expect(page).toHaveURL(/\/playlists\/\d+$/);
});

test('the chips filter the playlists and the covers change size', async ({ page }) => {
  await newUser(page, 'pl-filter');
  await create(page, 'Mattine');
  await page.goto('/playlists');
  const main = page.getByRole('main');
  const mine = main.getByRole('link', { name: 'Mattine', exact: true });
  const filters = page.getByRole('group', { name: 'Filtra le playlist' });
  const chip = (name: string) => filters.getByRole('button', { name: new RegExp(`^${name}`) });
  await expect(filters.getByRole('button', { name: /^Le mie\s*1$/ })).toBeVisible();
  await expect(chip('Tutte')).toHaveAttribute('aria-pressed', 'true');
  await chip('Condivise con me').click();
  await expect(mine).toHaveCount(0);
  await expect(main.getByRole('button', { name: /Crea una playlist\s*Scegli/ })).toHaveCount(0);
  await chip('Smart').click();
  await expect(mine).toHaveCount(0);
  await chip('Le mie').click();
  await expect(chip('Le mie')).toHaveAttribute('aria-pressed', 'true');
  await expect(mine).toBeVisible();
  await checkA11y(page);

  const sizes = page.getByRole('group', { name: 'Grandezza copertine' });
  await expect(sizes.getByRole('button', { name: 'Copertine medie' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  const saved = page.waitForResponse(
    (r) => r.url().endsWith('/api/me/prefs') && r.request().method() === 'PUT'
  );
  await sizes.getByRole('button', { name: 'Copertine grandi' }).click();
  await saved;
  await page.reload();
  await expect(sizes.getByRole('button', { name: 'Copertine grandi' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('"Crea una playlist" and the sidebar add playlists with free names', async ({ page }) => {
  await newUser(page, 'pl-new');
  await page.goto('/playlists');
  await page.getByRole('button', { name: /Crea una playlist\s*Scegli tu i brani/ }).click();
  await expect(page.getByText('Creata «Nuova playlist».')).toBeVisible();
  const nav = page.getByRole('navigation', { name: 'Navigazione principale' });
  await expect(nav.getByRole('link', { name: 'Nuova playlist', exact: true })).toBeVisible();

  await nav.getByRole('button', { name: 'Nuova playlist' }).click();
  await page.getByRole('menuitem', { name: /^Crea una playlist\s*Scegli tu i brani/ }).click();
  await expect(nav.getByRole('link', { name: 'Nuova playlist 2', exact: true })).toBeVisible();
  await expect(
    page.getByRole('link', { name: 'Nuova playlist 2', exact: true }).first()
  ).toBeVisible();
});

test('a listener sees the shared playlists and creates none', async ({ page, browser }) => {
  await newUser(page, 'pl-owner');
  const name = `Condivisa ${Date.now()}`;
  // Every sidebar sees this playlist until teardown. Keep it empty so deleting its owner
  // cannot race another test fetching its collage.
  const id = await create(page, name);
  const shared = await page.request.patch(`/api/playlists/${id}`, {
    data: { shared: true },
    headers: origin
  });
  expect(shared.ok()).toBe(true);
  const owner = await page.request.get('/api/auth/me');
  const ownerName = ((await owner.json()) as { display_name: string }).display_name;

  const context = await browser.newContext({ locale: 'it-IT' });
  const listener = await context.newPage();
  await newUser(listener, 'pl-listener', 'listener');
  await listener.goto('/playlists');
  const card = listener.getByRole('listitem').filter({ has: listener.getByRole('link', { name }) });
  await expect(card.getByText(`di ${ownerName} · condivisa con te`)).toBeVisible();
  await expect(listener.getByRole('button', { name: /Crea una playlist/ })).toHaveCount(0);
  const nav = listener.getByRole('navigation', { name: 'Navigazione principale' });
  await expect(nav.getByRole('button', { name: 'Nuova playlist' })).toHaveCount(0);
  await checkA11y(listener);
  await context.close();
});

test.describe('on a phone', () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test('the Home shows the whole line under a playlist', async ({ page, browserName }) => {
    await newUser(page, `pl-home-${browserName}`);
    await create(page, 'Sere lunghe', await someTracks(page, 3));
    await page.goto('/');
    const card = page
      .getByRole('listitem')
      .filter({ has: page.getByRole('link', { name: 'Sere lunghe' }) });
    const meta = card.getByText(/^3 brani · aggiornata /);
    await expect(meta).toBeVisible();
    expect(await meta.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true);
    await checkA11y(page);
  });
});
