import type { Page } from '@playwright/test';
import { mute, newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// The Albums page on the test server (tests/server.sh). Each test has a user
// of its own: the view and the cover size are preferences, the plays and favorites are per user.
test.use({ locale: 'it-IT' });

type Album = { id: number; title: string; artist_id?: number | null };

async function open(page: Page, browserName: string, path = '/albums'): Promise<void> {
  await newUser(page, `albums-${browserName}`);
  await mute(page, browserName === 'firefox');
  await page.goto(path);
  await expect(page.getByRole('heading', { level: 1, name: 'Album' })).toBeVisible();
}

const grid = (page: Page) => page.getByRole('list', { name: 'Album' });

/** The albums of the server in `query` order, as the page loads them. */
async function albums(page: Page, query: string): Promise<Album[]> {
  const answer = await page.request.get(`/api/albums?limit=500&${query}`);
  return ((await answer.json()) as { items: Album[] }).items;
}

test('the page shows the summary, the genres and the grid, and passes axe', async ({
  page,
  browserName
}) => {
  await open(page, browserName);
  const summary = page.getByRole('definition').first();
  const { albums: total } = (await (await page.request.get('/api/library/summary')).json()) as {
    albums: number;
  };
  await expect(summary).toHaveText(String(total));
  await expect(page.getByRole('combobox', { name: 'Genere: Tutti' })).toBeVisible();
  await expect(grid(page).getByRole('listitem').first()).toHaveAttribute(
    'aria-setsize',
    String(total)
  );
  await expect(page.getByRole('navigation', { name: 'Indice alfabetico' })).toBeVisible();
  await checkA11y(page);
  // One right-click menu serves every card: it names the album clicked.
  const [first, second] = await albums(page, '');
  for (const album of [first, second]) {
    const link = grid(page).getByRole('link', { name: album.title, exact: true });
    await link.click({ button: 'right' });
    await expect(page.getByRole('menu', { name: `Azioni per ${album.title}` })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.getByRole('menu')).toBeHidden();
  }
});

test('sorting and filtering go into the address', async ({ page, browserName }) => {
  await open(page, browserName);
  await page.getByRole('button', { name: /^Ordina:/ }).click();
  await page.getByRole('menuitemradio', { name: 'Titolo' }).click();
  await expect(page).toHaveURL(/\?sort=title$/);
  const [first] = await albums(page, 'sort=title');
  await expect(grid(page).getByRole('listitem').first().getByRole('link').first()).toHaveText(
    first.title
  );

  const genres = (await (await page.request.get('/api/genres')).json()) as {
    id: number;
    name: string;
    album_count: number;
  }[];
  const genre = genres.find((g) => g.album_count > 0)!;
  const picker = page.getByRole('combobox', { name: /^Genere:/ });
  await picker.click();
  const choice = page.getByRole('option', {
    name: new RegExp(`^${genre.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\s*\\d+$`)
  });
  await choice.click();
  await expect(page).toHaveURL(new RegExp(`sort=title&genre=${genre.id}$`));
  await expect(grid(page).getByRole('listitem').first()).toHaveAttribute(
    'aria-setsize',
    String(genre.album_count)
  );
  await expect(picker).toHaveAccessibleName(`Genere: ${genre.name} ${genre.album_count}`);
  await expect(picker).toBeFocused();
  // The address alone gives the page back.
  await page.reload();
  await expect(page.getByRole('button', { name: 'Ordina: Titolo' })).toBeVisible();
  await checkA11y(page);
});

test('the view and the cover size are saved in the preferences', async ({ page, browserName }) => {
  await open(page, browserName);
  await page.getByRole('button', { name: 'Copertine grandi' }).click();
  await expect(page.getByRole('button', { name: 'Copertine grandi' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await page.getByRole('button', { name: 'Vista a elenco' }).click();
  await expect(page).toHaveURL(/view=list/);
  const table = page.getByRole('table', { name: 'Album' });
  await expect(table.getByRole('columnheader', { name: 'Durata' })).toBeVisible();
  // The right click on any cell of a row opens the menu of its album, the artist cell too.
  const [first] = await albums(page, '');
  await table.getByRole('row').nth(1).getByRole('cell').nth(1).click({ button: 'right' });
  await expect(page.getByRole('menu', { name: `Azioni per ${first.title}` })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ album_view: 'list', cover_size: 'large' });
  await checkA11y(page);
  // Without the address the page opens in the view of the preferences.
  await page.goto('/albums');
  await expect(page.getByRole('table', { name: 'Album' })).toBeVisible();
});

test('the cover opens the album, in the grid and in the list', async ({ page, browserName }) => {
  await open(page, browserName);
  const [first] = await albums(page, '');
  // The cover repeats the title link for the pointer only: no second tab stop, no second link read.
  const cover = grid(page).getByRole('listitem').first().locator('a[aria-hidden="true"]');
  await expect(cover).toHaveAttribute('tabindex', '-1');
  await cover.click();
  await expect(page).toHaveURL(new RegExp(`/albums/${first.id}$`));
  await expect(page.getByRole('heading', { level: 1, name: first.title })).toBeVisible();

  await page.goto('/albums?view=list');
  const row = page.getByRole('table', { name: 'Album' }).getByRole('row').nth(1);
  await row.locator('a[aria-hidden="true"]').click();
  await expect(page).toHaveURL(new RegExp(`/albums/${first.id}$`));
});

test('the artist of an album opens the artist, in the grid and in the list', async ({
  page,
  browserName
}) => {
  await open(page, browserName);
  const [first] = await albums(page, '');
  expect(first.artist_id).not.toBeNull();
  const artist = `/artists/${first.artist_id}`;
  // The card that has the focus of the grid gives its artist a tab stop of its own.
  const link = grid(page).getByRole('listitem').first().locator(`a[href="${artist}"]`);
  await expect(link).toHaveAttribute('tabindex', '0');
  await link.hover();
  await expect(link).toHaveCSS('text-decoration-line', 'underline');
  await link.click();
  await expect(page).toHaveURL(new RegExp(`${artist}$`));
  await expect(page.getByRole('heading', { level: 1 })).toBeVisible();
  await checkA11y(page);

  await page.goto('/albums?view=list');
  const row = page.getByRole('table', { name: 'Album' }).getByRole('row').nth(1);
  await row.getByRole('cell').nth(1).getByRole('link').click();
  await expect(page).toHaveURL(new RegExp(`${artist}$`));
});

test('playing an album marks it "In ascolto"', async ({ page, browserName }) => {
  await open(page, browserName);
  // The album of the tone of 60 s (tests/server.sh): it plays long enough to be seen.
  const id = await trackId(page, 'Lungo');
  const track = (await (await page.request.get('/api/tracks?limit=500')).json()) as {
    items: { id: number; album_id: number }[];
  };
  const albumId = track.items.find((t) => t.id === id)!.album_id;
  const ordered = await albums(page, 'sort=title');
  const album = ordered.find((a) => a.id === albumId)!;
  await page.goto('/albums?sort=title');
  const index = page.getByRole('navigation', { name: 'Indice alfabetico' });
  const first = album.title.trim().normalize('NFD').charAt(0).toUpperCase();
  const letter = first >= 'A' && first <= 'Z' ? first : '#';
  await index.getByRole('button', { name: letter, exact: true }).click();
  const card = grid(page)
    .getByRole('listitem')
    .filter({ has: page.getByRole('link', { name: album.title, exact: true }) });
  await card.hover();
  await card.getByRole('button', { name: `Riproduci ${album.title}` }).click();
  await expect(card.getByText('In ascolto')).toBeVisible();
  await card.getByRole('button', { name: `Metti in pausa ${album.title}` }).click();
  await expect(card.getByText('In pausa')).toBeVisible();
  await expect(
    card.getByRole('button', { name: `Aggiungi ai preferiti ${album.title}` })
  ).toBeVisible();
  await expect(card.getByRole('button', { name: `Altre azioni per ${album.title}` })).toBeVisible();
  await checkA11y(page);
});
