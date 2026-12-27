import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { tracksWithoutCovers } from './library';

// The page of a smart playlist: its owner, and a user who sees it
// shared. In Italian.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

type Found = { id: number; title: string };

/** Rates `track` for the signed-in user. */
async function rate(page: Page, track: Found, rating: number) {
  const answer = await page.request.put(`/api/ratings/track/${track.id}`, {
    data: { rating },
    headers: origin
  });
  expect(answer.status()).toBe(204);
}

const table = (page: Page) => page.getByRole('table', { name: 'Brani della playlist' });
const titles = (page: Page) => table(page).locator('[data-index] .name');
const editRules = (page: Page) => page.getByRole('link', { name: 'Modifica regole' });

test('a shared smart playlist has the tracks of its owner, and a copy those of the viewer', async ({
  page
}) => {
  await newUser(page, 'smart-owner');
  const [best, good, poor, theirs] = await tracksWithoutCovers(page, 4);
  await rate(page, best, 5);
  await rate(page, good, 4);
  await rate(page, poor, 2);
  const made = await page.request.post('/api/playlists', {
    data: {
      name: 'Le migliori',
      smart: {
        v: 1,
        match: 'all',
        rules: [{ field: 'rating', op: 'gte', value: 4 }],
        order: 'rating',
        limit: null
      }
    },
    headers: origin
  });
  expect(made.status()).toBe(201);
  const id = ((await made.json()) as { id: number }).id;
  const shared = await page.request.patch(`/api/playlists/${id}`, {
    data: { shared: true },
    headers: origin
  });
  expect(shared.status()).toBe(204);

  await page.goto(`/playlists/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Le migliori' })).toBeVisible();
  await expect(page.getByRole('main').getByText('SMART', { exact: true })).toBeVisible();
  await expect(
    page.getByRole('list', { name: 'Regole della playlist' }).getByRole('listitem')
  ).toHaveText(['Voto almeno 4 stelle']);
  await expect(page.getByText(/^Creata da te · 2 brani · .* · Si aggiorna da sola$/)).toBeVisible();
  await expect(page.getByText('Ordinati per voto più alto')).toBeVisible();
  await expect(titles(page)).toHaveText([best.title, good.title]);
  await expect(table(page).getByRole('img', { name: '5 stelle' })).toBeVisible();
  // No manual order or removal in a smart playlist.
  await expect(table(page).getByRole('button', { name: /^Azioni per / })).toHaveCount(0);
  await checkA11y(page);

  await editRules(page).click();
  await expect(page).toHaveURL(new RegExp(`/playlists/${id}/rules$`));
  await expect(page.getByRole('heading', { level: 1, name: 'Le migliori' })).toBeVisible();
  const rules = page.getByRole('region', { name: 'Regole' });
  await expect(rules.getByRole('listitem')).toHaveCount(1);
  await expect(rules.getByRole('button', { name: '4 stelle' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );

  // Edited rules are saved on the same playlist: "almeno 5 stelle" keeps only the best track.
  await rules.getByRole('button', { name: '5 stelle' }).click();
  await expect(rules.locator('.hits')).toHaveText('1 brano');
  await expect(
    page.getByRole('complementary', { name: 'Selezionati dalle regole' }).locator('.n')
  ).toHaveText('1');
  await checkA11y(page);
  await page.getByRole('button', { name: 'Salva playlist smart' }).click();
  await expect(
    page.getByText('Salvata «Le migliori»: 1 brano. Si aggiornerà da sola.')
  ).toBeVisible();
  await expect(page).toHaveURL(new RegExp(`/playlists/${id}$`));
  await expect(
    page.getByRole('list', { name: 'Regole della playlist' }).getByRole('listitem')
  ).toHaveText(['Voto almeno 5 stelle']);
  await expect(titles(page)).toHaveText([best.title]);

  // Another user: the tracks of the owner's ratings, with the ratings of who reads.
  await newUser(page, 'smart-viewer');
  await rate(page, theirs, 5);
  await page.goto(`/playlists/${id}`);
  await expect(page.getByRole('heading', { level: 1, name: 'Le migliori' })).toBeVisible();
  await expect(page.getByText(/^di .+ · 1 brano · /)).toBeVisible();
  await expect(titles(page)).toHaveText([best.title]);
  await expect(editRules(page)).toHaveCount(0);
  await checkA11y(page);
  await page.goto(`/playlists/${id}/rules`);
  await expect(page.getByText('Pagina non trovata.')).toBeVisible();

  // The copy has the same rules, on the data of the viewer.
  await page.goto(`/playlists/${id}`);
  await page.getByRole('button', { name: 'Salva una copia' }).click();
  await expect(page).not.toHaveURL(new RegExp(`/playlists/${id}$`));
  await expect(page.getByRole('heading', { level: 1, name: 'Le migliori' })).toBeVisible();
  await expect(titles(page)).toHaveText([theirs.title]);
  await expect(editRules(page)).toBeVisible();
});

test('the rules name a genre and an artist that have no tracks now', async ({ page }) => {
  await newUser(page, 'smart-gone');
  await tracksWithoutCovers(page, 1);
  const read = async (path: string) => (await page.request.get(path)).json();
  const [genre] = await read('/api/genres');
  const [artist] = (await read('/api/artists')).items;
  const rules = [
    { field: 'genre', op: 'is', value: genre.id },
    { field: 'artist', op: 'not', value: artist.id }
  ];
  const made = await page.request.post('/api/playlists', {
    data: { name: 'Tornano', smart: { v: 1, match: 'all', rules, order: 'title' } },
    headers: origin
  });
  expect(made.status()).toBe(201);
  // The lists of the library hold only what has tracks.
  await page.route('**/api/genres', (route) => route.fulfill({ json: [] }));
  await page.route('**/api/smart/artists', (route) => route.fulfill({ json: [] }));
  await page.goto(`/playlists/${(await made.json()).id}`);
  await expect(
    page.getByRole('list', { name: 'Regole della playlist' }).getByRole('listitem')
  ).toHaveText([`Genere è ${genre.name}`, `Artista non è ${artist.name}`]);
  await checkA11y(page);

  await editRules(page).click();
  const value = (n: number) => page.getByRole('button', { name: `Valore della regola ${n}` });
  await expect(value(1)).toContainText(genre.name);
  await expect(value(2)).toContainText(artist.name);
  await expect(value(2)).toContainText('non disponibile');
  await value(2).click();
  const dialog = page.getByRole('dialog');
  const box = dialog.getByRole('checkbox', { name: artist.name });
  await expect(box).toBeChecked();
  await box.uncheck();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: 'Salva playlist smart' })).toBeDisabled();
  await checkA11y(page);
});
