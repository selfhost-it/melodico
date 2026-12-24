import type { Page } from '@playwright/test';
import { bookView, filters, grid, setProgress, startList, titles } from './audiobook-fixtures';
import { checkA11y, expect, test } from './fixtures';

test.use(bookView);

const index = (page: Page) => page.getByRole('navigation', { name: 'Indice alfabetico' });

test('library totals, order, portrait covers, status and history', async ({
  page,
  browserName
}) => {
  await startList(page, browserName);
  await page.goto('/audiobooks');
  await expect(page.getByRole('heading', { name: 'Audiolibri', level: 1 })).toBeVisible();
  await expect(page.getByRole('definition')).toHaveText(['3', '30', '< 1', '1']);
  await expect(filters(page).getByRole('button')).toHaveText([
    /Tutti\s*3/,
    /In corso\s*1/,
    /Da iniziare\s*2/,
    /Finiti\s*0/,
    /Serie\s*2/
  ]);
  const first = grid(page).getByRole('listitem').first();
  await expect(titles(first)).toHaveText('The Lighthouse');
  await expect(first).toContainText('Cap. 6 di 24');
  const cover = first.locator('.cover');
  await expect(cover).toHaveCSS('aspect-ratio', '5 / 7');
  await expect(first.locator('.progress')).toHaveCSS('height', '4px');
  await checkA11y(page);
  for (const size of ['piccole', 'grandi', 'medie']) {
    const button = page.getByRole('button', { name: 'Copertine ' + size });
    await button.click();
    await expect(button).toHaveAttribute('aria-pressed', 'true');
  }
  const sort = page.getByRole('combobox', { name: /^Ordina:/ });
  await expect(sort).toContainText('Ascoltati di recente');
  await sort.click();
  await expect(page.getByRole('option')).toHaveCount(5);
  await page.getByRole('option', { name: 'Durata' }).click();
  await expect(page).toHaveURL(/sort=duration$/);
  await filters(page).getByRole('button', { name: /Serie/ }).click();
  await expect(page).toHaveURL(/sort=duration&filter=series$/);
  await expect(titles(grid(page))).toHaveText(['Crossing', 'The Lighthouse']);
  await filters(page)
    .getByRole('button', { name: /Finiti/ })
    .click();
  await expect(page.getByText('Nessun audiolibro in questo filtro.')).toBeVisible();
  await expect(page.getByRole('definition')).toHaveText(['3', '30', '< 1', '1']);
  await page.goBack();
  await expect(filters(page).getByRole('button', { name: /Serie/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('alphabet changes sort and focuses the first book, also on a phone', async ({
  page,
  browserName
}) => {
  await startList(page, browserName);
  await page.goto('/audiobooks');
  const missing = index(page).getByText('A', { exact: true });
  await expect(missing).toHaveAttribute('aria-disabled', 'true');
  await expect(missing).toHaveAttribute('title', 'Nessun audiolibro con questa lettera');
  const c = index(page).getByRole('button', { name: 'C', exact: true });
  await c.click();
  await expect(page).toHaveURL(/sort=title$/);
  await expect(c).toHaveAttribute('aria-current', 'location');
  await expect(grid(page).locator('[data-index]:focus-within')).toContainText('Crossing');
  await page.setViewportSize({ width: 390, height: 844 });
  await expect(page.getByRole('button', { name: 'Vista a elenco' })).toBeInViewport();
  await expect
    .poll(() => page.locator('.content').evaluate((el) => el.scrollWidth - el.clientWidth))
    .toBe(0);
  await checkA11y(page);
});

test('the compact bar keeps totals and clears the active filter with reduced motion', async ({
  page,
  browserName
}) => {
  await startList(page, browserName);
  await page.emulateMedia({ reducedMotion: 'reduce' });
  await page.goto('/audiobooks?filter=in_progress');
  await expect(grid(page).getByRole('listitem')).toHaveCount(1);
  await page.locator('.content').evaluate((el) => {
    el.scrollTop = el.scrollHeight;
  });
  const bar = page.locator('.list-page > .bar');
  await expect(bar.locator('h1')).toHaveCSS('font-size', '22px');
  await expect(bar.locator('h1')).toHaveCSS('transition-duration', '0s');
  await expect(bar).toContainText('3 audiolibri · 30 capitoli · < 1 ora · 1 autore');
  await expect(bar).toContainText(/Stato:\s*In corso\s*1/);
  const clear = bar.getByRole('button', { name: 'Rimuovi il filtro In corso' });
  await expect(clear).toHaveCSS('width', '44px');
  await expect(clear).toHaveCSS('height', '44px');
  await checkA11y(page);
  await clear.click();
  await expect(page).toHaveURL(/\/audiobooks$/);
  await expect(grid(page).getByRole('listitem')).toHaveCount(3);
});

test('an empty library explains where to add books', async ({ page, browserName }) => {
  await startList(page, browserName);
  await page.route('**/api/audiobooks?*', (route) =>
    route.fulfill({ json: { items: [], total: 0 } })
  );
  await page.goto('/audiobooks');
  await expect(page.getByText('Nessun audiolibro', { exact: true })).toBeVisible();
  await expect(page.getByText(/Aggiungi audiolibri alla cartella/)).toBeVisible();
  await checkA11y(page);
});

test('list view remembers the choice, shows listening states and jumps to a row', async ({
  page,
  browserName
}) => {
  const books = await startList(page, browserName);
  const crossing = books.find((book) => book.title === 'Crossing')!;
  await setProgress(page, crossing.id, crossing.duration_ms);
  await page.goto('/audiobooks');
  await page.getByRole('button', { name: 'Vista a elenco' }).click();
  await expect(page).toHaveURL(/view=list/);
  const table = page.getByRole('table', { name: 'Audiolibri' });
  await expect(table.getByRole('columnheader')).toHaveText([
    'Titolo',
    'Autore',
    'Letto da',
    'Capitoli',
    'Durata',
    'Ascolto',
    'Azioni'
  ]);
  const rows = table.getByRole('row');
  await expect(rows).toHaveCount(4);
  await expect(rows.nth(1)).toHaveCSS('height', '60px');
  await expect(rows.nth(1).getByRole('cell')).toHaveCount(7);
  await expect(rows.nth(1).getByRole('cell').nth(2)).toHaveText('Mia Vale');
  await expect(rows.nth(1).getByRole('cell').nth(5)).toHaveText('22%');
  await expect(rows.nth(2)).toContainText('Finito');
  await expect(rows.nth(3)).toContainText('Da iniziare');
  await checkA11y(page);
  await index(page).getByRole('button', { name: 'C', exact: true }).click();
  await expect(table.getByRole('link', { name: 'Crossing' })).toBeFocused();
  await expect
    .poll(async () => (await page.request.get('/api/me/prefs')).json())
    .toMatchObject({ book_view: 'list' });
  await page.goto('/audiobooks');
  await expect(table).toBeVisible();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/audiobooks?view=list');
  await expect(rows.nth(1).getByRole('button', { name: /Riprendi/ })).toBeVisible();
  await expect(table.getByRole('columnheader', { name: 'Letto da' })).toHaveCount(0);
  await expect
    .poll(() => page.locator('.content').evaluate((el) => el.scrollWidth - el.clientWidth))
    .toBe(0);
  await checkA11y(page);
});
