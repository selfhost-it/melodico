import type { Page } from '@playwright/test';
import { newUser } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { trackId } from './library';

// The rules editor of the smart playlists. In Italian.
test.use({ locale: 'it-IT' });

const origin = { 'sec-fetch-site': 'same-origin' };

type Rule = { field: string; op: string; value: unknown };

/** The tracks that `rules` give now to the signed-in user, as the API counts them. */
async function total(page: Page, match: 'all' | 'any', rules: Rule[], limit?: number) {
  const answer = await page.request.post('/api/smart/preview', {
    data: { v: 1, match, rules, order: 'rating', limit: limit ?? null },
    headers: origin
  });
  expect(answer.status()).toBe(200);
  return ((await answer.json()) as { total: number }).total;
}

const heading = (page: Page) => page.getByRole('heading', { level: 1 });
const selected = (page: Page) =>
  page.getByRole('complementary', { name: 'Selezionati dalle regole' }).locator('.n');
const rules = (page: Page) => page.getByRole('region', { name: 'Regole' }).getByRole('listitem');
const previewRows = (page: Page) =>
  page.getByRole('table', { name: 'Brani della playlist' }).getByRole('row');
const never = { field: 'plays', op: 'never', value: null };

test('a new smart playlist starts from a preset and shows its empty states', async ({ page }) => {
  await newUser(page, 'smart-empty');
  await page.goto('/playlists/new-smart');
  await expect(page).toHaveTitle('Nuova playlist smart – melodico');
  // The first preset, on the genre Electronic of the test library: a new user has rated nothing,
  // so no track has 4 stars.
  await expect(page.getByRole('button', { name: '★★★★ Elettronica' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(heading(page)).toHaveText('Electronic da 4 stelle');
  await expect(page.getByText('Nome proposto dalle regole. Puoi cambiarlo.')).toBeVisible();
  await expect(rules(page)).toHaveCount(2);
  await expect(
    page.getByText(
      'Nessun brano rispetta queste regole. Prova a togliere una regola o a scegliere "almeno una".'
    )
  ).toBeVisible();
  await expect(selected(page)).toHaveText('0');
  await checkA11y(page);

  await rules(page).first().getByRole('button', { name: 'Elimina la regola' }).click();
  await rules(page).first().getByRole('button', { name: 'Elimina la regola' }).click();
  await expect(
    page.getByText('Nessuna regola: la playlist conterrebbe tutta la libreria.')
  ).toBeVisible();
  await expect(page.getByRole('button', { name: '★★★★ Elettronica' })).toHaveAttribute(
    'aria-pressed',
    'false'
  );
  await expect(heading(page)).toHaveText('Nuova playlist smart');
  const all = await total(page, 'all', []);
  await expect(selected(page)).toHaveText(String(all));
  await expect(previewRows(page)).toHaveCount(Math.min(all, 40) + 1);
  await checkA11y(page);

  await page.getByRole('button', { name: 'Annulla' }).click();
  await expect(page).toHaveURL(/\/playlists$/);
});

test('the rules change from the keyboard, the preview follows, and the playlist is saved', async ({
  page
}) => {
  await newUser(page, 'smart-edit');
  await page.goto('/playlists/new-smart');
  await page.getByRole('button', { name: 'Mai ascoltati' }).click();
  await expect(heading(page)).toHaveText('Mai ascoltati');
  await expect(rules(page)).toHaveCount(1);
  await expect(selected(page)).toHaveText(String(await total(page, 'all', [never])));

  // "Aggiungi regola" → "Durata": "più di 5 min".
  await page.getByRole('button', { name: 'Aggiungi regola' }).focus();
  await page.keyboard.press('Enter');
  await page.getByRole('menuitem', { name: 'Durata' }).focus();
  await page.keyboard.press('Enter');
  await expect(rules(page)).toHaveCount(2);
  const length = rules(page).nth(1);
  await expect(length.getByRole('group', { name: 'Valore della regola 2' })).toContainText('5 min');
  // The new rule takes the focus, on its field.
  await expect(length.getByRole('combobox', { name: /Campo della regola 2/ })).toBeFocused();
  await length.getByRole('button', { name: 'Diminuisci' }).focus();
  await expect(length.getByRole('button', { name: 'Diminuisci' })).toBeFocused();
  await page.keyboard.press('Space');
  await expect(length.getByRole('group', { name: 'Valore della regola 2' })).toContainText('4 min');
  await expect(heading(page)).toHaveText('Nuova playlist smart');
  // The tracks of the test library last seconds: none is longer than 4 minutes.
  await expect(selected(page)).toHaveText('0');
  await expect(page.getByText(/^Nessun brano rispetta queste regole/)).toBeVisible();

  // The operator, from the keyboard: "meno di".
  await length.getByRole('combobox', { name: /Operatore della regola 2/ }).focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('option', { name: 'meno di' })).toBeVisible();
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');
  await expect(length.getByRole('combobox', { name: /Operatore della regola 2/ })).toContainText(
    'meno di'
  );
  const short = { field: 'duration', op: 'lt', value: 4 };
  await expect(selected(page)).toHaveText(String(await total(page, 'all', [never, short])));
  await expect(length.locator('.hits')).toHaveText(
    new RegExp(`^${await total(page, 'all', [short])} bran[oi]$`)
  );

  await page.getByRole('button', { name: 'almeno una' }).focus();
  await page.keyboard.press('Space');
  await expect(page.getByRole('button', { name: 'almeno una' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(rules(page).nth(1).locator('.conj')).toHaveText('o');
  await expect(selected(page)).toHaveText(String(await total(page, 'any', [never, short])));

  await page.getByRole('switch', { name: 'Limita il numero di brani' }).focus();
  await page.keyboard.press('Space');
  await expect(selected(page)).toHaveText(String(await total(page, 'any', [never, short], 50)));
  await checkA11y(page);

  await page.getByRole('button', { name: 'Rinomina' }).click();
  await page.getByRole('textbox', { name: 'Nome della playlist' }).fill('Brevi');
  await page.keyboard.press('Enter');
  await expect(heading(page)).toHaveText('Brevi');
  await expect(page.getByText('Nome scelto da te.')).toBeVisible();

  // The field is 640 px at most, with the confirm right beside it; a name written and not
  // confirmed is the one saved.
  await page.getByRole('button', { name: 'Rinomina' }).click();
  const field = page.getByRole('textbox', { name: 'Nome della playlist' });
  await field.fill('Brevi e nuovi');
  const box = (await field.boundingBox())!;
  const confirm = (await page.getByRole('button', { name: 'Conferma il nome' }).boundingBox())!;
  expect(box.width).toBeLessThanOrEqual(640);
  expect(confirm.x - (box.x + box.width)).toBeLessThan(24);
  await checkA11y(page);

  const count = await total(page, 'any', [never, short], 50);
  await page.getByRole('button', { name: 'Salva playlist smart' }).click();
  const unit = count === 1 ? 'brano' : 'brani';
  await expect(
    page.getByText(`Salvata «Brevi e nuovi»: ${count} ${unit}. Si aggiornerà da sola.`)
  ).toBeVisible();
  await expect(page).toHaveURL(/\/playlists\/\d+$/);
  await expect(heading(page)).toHaveText('Brevi e nuovi');
  await expect(page.getByRole('main').getByText('SMART', { exact: true })).toBeVisible();
});

test('favorites in a genre become live rules beyond the first page of Tracks', async ({ page }) => {
  await newUser(page, 'smart-tracks');
  const favorite = async (title: string) => {
    const id = await trackId(page, title);
    expect((await page.request.put('/api/favorites/track/' + id, { headers: origin })).ok()).toBe(
      true
    );
    return id;
  };
  // Three rock favorites from the same album, one disabled. Blu is Ambient.
  await favorite('Est');
  await favorite('Ovest');
  const off = await favorite('Zenit');
  expect((await page.request.put('/api/disabled-tracks/' + off, { headers: origin })).ok()).toBe(
    true
  );
  await favorite('Blu');
  const created: unknown[] = [];
  page.on('request', (r) => {
    if (r.method() === 'POST' && r.url().endsWith('/api/playlists')) created.push(r.postDataJSON());
  });

  // Shorten the first real page and withhold the cursor to prevent prefetching a second row.
  const pages: string[] = [];
  page.on('request', (r) => {
    if (new URL(r.url()).pathname === '/api/tracks') pages.push(r.url());
  });
  await page.route(
    (url) => url.pathname === '/api/tracks' && url.searchParams.has('genre'),
    async (route) => {
      const url = new URL(route.request().url());

      url.searchParams.set('limit', '1');
      const response = await route.fetch({ url: url.href });
      const body = await response.json();
      expect(body.total).toBe(3);
      expect(body.next).toBeTruthy();
      await route.fulfill({ response, json: { ...body, next: null } });
    }
  );
  await page.goto('/tracks');
  const status = page.getByRole('group', { name: 'Filtra per stato' });
  await status.getByRole('button', { name: /^Preferiti/ }).click();
  await expect(page).toHaveURL('/tracks?status=favorites');
  await page.getByRole('combobox', { name: /^Genere/ }).click();
  await page.getByRole('option', { name: 'Rock', exact: true }).click();
  await expect(page.getByRole('table', { name: 'Brani' })).toHaveAttribute('aria-rowcount', '2');
  const genre = Number(new URL(page.url()).searchParams.get('genre'));
  pages.length = 0;
  expect(genre).toBeGreaterThan(0);
  const smart = {
    v: 1,
    match: 'all',
    order: 'artist_album',
    limit: null,
    rules: [
      { field: 'favorite', op: 'is', value: true },
      { field: 'genre', op: 'is', value: genre }
    ]
  };
  const preview = page.waitForRequest((r) => new URL(r.url()).pathname === '/api/smart/preview');
  await page.getByRole('button', { name: 'Salva come playlist smart' }).press('Enter');
  const request = await preview;
  expect(request.postDataJSON()).toEqual(smart);
  expect(new URL(request.url()).searchParams.get('limit')).toBe('40');
  await expect(rules(page)).toHaveCount(2);
  await expect(selected(page)).toHaveText('2');
  await expect(previewRows(page)).toHaveCount(3);
  await expect(previewRows(page).nth(1)).toContainText('Est');
  await expect(previewRows(page).nth(2)).toContainText('Ovest');
  expect(pages).toHaveLength(0);
  expect(created).toEqual([]);
  await checkA11y(page);
  await page.getByRole('button', { name: 'Rinomina' }).click();
  await page.getByRole('textbox', { name: 'Nome della playlist' }).fill('Dalla bussola');
  await page.keyboard.press('Enter');
  await page.getByRole('button', { name: 'Salva playlist smart' }).press('Enter');
  await expect(page).toHaveURL(/\/playlists\/\d+$/);
  expect(created).toEqual([{ name: 'Dalla bussola', smart }]);
  const titles = page
    .getByRole('table', { name: 'Brani della playlist' })
    .locator('[data-index] .name');
  await expect(titles).toHaveText(['Est', 'Ovest']);
  await favorite('Nadir');
  await page.reload();
  await expect(heading(page)).toHaveText('Dalla bussola');
  await expect(titles).toHaveText(['Est', 'Ovest', 'Nadir']);
  expect(created).toHaveLength(1);
  await checkA11y(page);
});
