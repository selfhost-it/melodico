import type { Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { mute, userWith } from './accounts';
import { checkA11y, expect, signIn, test } from './fixtures';
import { hold, longAuthors } from './long-lists';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });

const grid = (page: Page) => page.getByRole('list', { name: 'Autori', exact: true });
const index = (page: Page) => page.getByRole('navigation', { name: 'Vai alla lettera' });
const featured = (page: Page) => page.getByRole('region', { name: 'I più ascoltati' });
const scroll = (page: Page, top: number) =>
  page.locator('.content').evaluate((el, top) => void (el.scrollTop = top), top);

async function books(page: Page): Promise<Audiobook[]> {
  const response = await page.request.get('/api/audiobooks');
  return (await response.json()).items;
}

test.describe('audiobook access alone', () => {
  test.beforeEach(async ({ page, playwright, baseURL, browserName }) => {
    await userWith(page, await playwright.request.newContext({ baseURL }), 'authors', {
      music: false,
      audiobooks: true,
      radio: false
    });
    await mute(page, browserName === 'firefox');
    await expect.poll(async () => (await books(page)).length).toBe(3);
  });

  test('one credit for three books, with playback from the portrait', async ({ page }) => {
    const [book] = await books(page);
    await page.goto('/audiobooks');
    await page.getByRole('link', { name: 'Autori', exact: true }).click();
    await expect(page).toHaveTitle('Autori – melodico');
    await expect(grid(page).getByRole('link', { name: 'Ada North' })).toHaveAttribute(
      'href',
      `/authors/${book.author_ids[0]}`
    );
    await expect(grid(page).getByText('3 libri')).toBeVisible();
    await expect(grid(page).getByText('N', { exact: true })).toBeVisible();
    await expect(page.locator('dl.summary dd')).toHaveText(['1', '0', '3', '< 1']);
    await expect(page.getByRole('group', { name: 'Filtra per genere' })).toHaveCount(0);
    await expect(featured(page)).toHaveCount(0);
    await expect(index(page).getByRole('button', { name: 'N' })).toHaveAttribute(
      'aria-current',
      'location'
    );
    await expect(index(page).getByText('A', { exact: true })).toHaveAttribute(
      'aria-disabled',
      'true'
    );
    await checkA11y(page);

    const card = grid(page).getByRole('article');
    await card.getByRole('button', { name: 'Inizia · Crossing' }).click();
    await expect(card.getByText('In ascolto')).toBeVisible();
    await expect(page.getByRole('banner')).toContainText('Crossing');
    await card.getByRole('button', { name: 'Pausa · Crossing' }).click();
    await expect(card.getByText('In pausa')).toBeVisible();
    await expect(card.getByRole('button', { name: 'Riprendi · Crossing' })).toBeVisible();
    await expect(page).toHaveURL(/\/authors$/);
  });

  test('saved progress drives the ranking, next volume and table percentage', async ({ page }) => {
    const library = await books(page);
    const book = library.find((b) => b.title === 'The Lighthouse')!;
    await page.goto('/authors');
    await expect(grid(page)).toBeVisible();
    const response = await page.request.put(`/api/audiobooks/${book.id}/progress`, {
      headers: { 'sec-fetch-site': 'same-origin' },
      data: { position_ms: 5200 }
    });
    expect(response.ok()).toBe(true);
    await page.reload();
    await expect(featured(page).getByRole('link', { name: 'Ada North' })).toBeVisible();
    const row = featured(page).getByRole('list');
    const columnWidth = await row.evaluate(
      (el) =>
        (el.getBoundingClientRect().width - 2 * parseFloat(getComputedStyle(el).columnGap)) / 3
    );
    const card = await row.getByRole('article').boundingBox();
    expect(card?.width).toBeCloseTo(columnWidth, 0);
    await expect(
      featured(page).getByRole('button', { name: 'Riprendi · The Lighthouse' })
    ).toBeVisible();
    await page.getByRole('button', { name: 'Elenco', exact: true }).click();
    await expect(page).toHaveURL(/view=list/);
    const table = page.getByRole('table', { name: 'Autori' });
    await expect(table.getByText('Nessuna foto')).toBeVisible();
    const total = library.reduce((sum, b) => sum + b.duration_ms, 0);
    await expect(table.getByText(`${Math.round(520000 / total)}%`)).toBeVisible();
    await expect(table.getByRole('button', { name: 'Riprendi · The Lighthouse' })).toBeVisible();
    await checkA11y(page);
  });
});

test('the compact bar keeps totals while filtering and jumps to a surname', async ({ page }) => {
  await signIn(page);
  await longAuthors(page);
  await page.goto('/authors');
  await expect(featured(page).getByRole('link')).toHaveText(['Ada A002', 'Ada A001', 'Ada A000']);
  await expect(grid(page).locator('img').first()).toHaveAttribute(
    'src',
    /authors\/1\/image\?size=256&v=v1/
  );
  const filters = page.getByRole('group', { name: 'Filtra per genere' });
  await filters.getByRole('button', { name: /^Jazz/ }).click();
  await expect(page.getByRole('heading', { name: 'Jazz' })).toBeVisible();
  await expect(page.getByText('52 autori', { exact: true })).toBeVisible();
  await expect(featured(page)).toHaveCount(0);
  await scroll(page, 1500);
  await expect(page.getByText('624 autori · 5 con foto · 1.248 libri · 4.992 ore')).toBeVisible();
  await checkA11y(page);
  await page.getByRole('button', { name: 'Rimuovi il filtro di genere Jazz' }).click();
  await expect(page).not.toHaveURL(/genre=/);
  await index(page).getByRole('button', { name: 'T', exact: true }).click();
  await expect(page.locator('[data-index]:focus-within')).toHaveAttribute('data-index', '456');

  await scroll(page, 0);
  const first = grid(page).getByRole('link').first();
  await page.getByRole('button', { name: 'Più ascoltati', exact: true }).click();
  await expect(first).toHaveText('Ada A002');
  await expect(index(page)).toHaveCount(0);
  await page.getByRole('button', { name: 'Aggiunti di recente' }).click();
  await expect(first).toHaveText('Ada Z623');
  await expect(index(page)).toHaveCount(0);
  await checkA11y(page);
});

test('narrow screens use a select and fit both views', async ({ page }) => {
  await signIn(page);
  await longAuthors(page);
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto('/authors');
  await expect(grid(page)).toBeVisible();
  await page.getByRole('combobox', { name: /^Ordina gli autori/ }).click();
  await page.getByRole('option', { name: 'Più ascoltati' }).click();
  await expect(page).toHaveURL(/sort=heard/);
  await expect(index(page)).toHaveCount(0);
  await page.setViewportSize({ width: 320, height: 568 });
  const overflow = () => page.locator('.content').evaluate((el) => el.scrollWidth - el.clientWidth);
  await expect.poll(overflow).toBe(0);
  await page.getByRole('button', { name: 'Elenco', exact: true }).click();
  await expect(page.getByRole('table', { name: 'Autori' })).toBeVisible();
  await expect.poll(overflow).toBe(0);
  await checkA11y(page);
});

test('no authors or requests without the library', async ({ page, playwright, baseURL }) => {
  await userWith(page, await playwright.request.newContext({ baseURL }), 'no-authors', {
    music: true,
    audiobooks: false,
    radio: false
  });
  const requests: string[] = [];
  page.on('request', (r) => {
    if (r.url().includes('/api/audiobooks')) requests.push(r.url());
  });
  await page.goto('/authors');
  await expect(page.getByText('Non hai accesso a questa libreria.')).toBeVisible();
  await expect(page.getByRole('link', { name: 'Autori' })).toHaveCount(0);
  await checkA11y(page);
  expect(requests).toEqual([]);
});

test.describe('loading, retry and empty credits', () => {
  test.use({ expectedErrors: [/status of 422/] });
  test('retries both queries after an error', async ({ page }) => {
    await signIn(page);
    const endpoint = '**/api/audiobooks/authors';
    let pages = 0;
    await page.route('**/api/audiobooks?sort=added*', (route) => {
      pages++;
      return route.fulfill({ json: { items: [], total: 0 } });
    });
    await page.route(endpoint, (route) => route.fulfill({ json: { items: [] } }));
    await page.route(
      endpoint,
      (route) =>
        route.fulfill({
          status: 422,
          json: { error: { code: 'invalid_request', message: 'Invalid' } }
        }),
      { times: 1 }
    );
    const answer = await hold(page, endpoint);
    await page.goto('/authors');
    await expect(page.locator('main [aria-busy="true"]')).toBeVisible();
    await expect.poll(() => pages).toBe(1);
    answer();
    await page.getByRole('button', { name: 'Riprova' }).click();
    await expect(page.getByText('Nessun autore', { exact: true })).toBeVisible();
    expect(pages).toBe(2);
    await checkA11y(page);
  });
});

test('search finds a name or title and resets between library pages', async ({ page }) => {
  await signIn(page);
  await expect.poll(async () => (await books(page)).length).toBe(3);
  await page.goto('/authors');
  await expect(grid(page)).toBeVisible();
  const field = page.getByRole('searchbox', { name: 'Cerca autori e audiolibri' });
  await page.keyboard.press('ControlOrMeta+k');
  await expect(field).toBeFocused();
  for (const word of ['north', 'lighthouse']) {
    await field.fill(word);
    await expect(grid(page).getByRole('link')).toHaveText('Ada North');
  }
  await field.fill('zzz');
  await expect(
    page.getByRole('region', { name: 'Tutti gli autori' }).getByRole('status')
  ).toHaveText('Nessun autore per questa ricerca.');
  await expect(grid(page)).toHaveCount(0);
  await checkA11y(page);
  await page.getByRole('link', { name: 'Libri', exact: true }).click();
  const other = page.getByRole('searchbox', { name: 'Cerca negli audiolibri' });
  await expect(other).toHaveValue('');
  await page.getByRole('link', { name: 'Autori', exact: true }).click();
  await expect(field).toHaveValue('');
  await expect(grid(page)).toBeVisible();
});

test('the result count and letters follow search while the library totals stay put', async ({
  page
}) => {
  await signIn(page);
  await longAuthors(page);
  await page.goto('/authors');
  await expect(featured(page)).toBeVisible();
  await page.getByRole('searchbox').fill('Tales 456');
  await expect(featured(page)).toHaveCount(0);
  await expect(page.getByText('1 autore', { exact: true })).toBeVisible();
  await expect(grid(page).getByRole('link')).toHaveText('Ada T456');
  await expect(index(page).getByRole('button')).toHaveText('T');
  await expect(page.locator('dl.summary dd').first()).toHaveText('624');
  await expect(page.getByRole('button', { name: /^Jazz/ })).toContainText('52');
  await checkA11y(page);
});

test('a letter jump stays aligned when clearing a genre restores featured authors', async ({
  page
}) => {
  await signIn(page);
  await longAuthors(page);
  const jump = async () => {
    await expect(featured(page).getByRole('link')).toHaveCount(3);
    await index(page).getByRole('button', { name: 'T', exact: true }).click();
    const row = page.locator('[data-index]:focus-within');
    await expect(row).toHaveAttribute('data-index', '456');
    await expect(row).toBeInViewport({ ratio: 0.9 });
    return (await row.boundingBox())!.y;
  };

  await page.goto('/authors?view=list');
  const top = await jump();
  await page.goto('/authors?genre=Jazz&view=list');
  await expect(page.getByText('52 autori', { exact: true })).toBeVisible();
  await expect(featured(page)).toHaveCount(0);
  await scroll(page, 1500);
  await page.getByRole('button', { name: 'Rimuovi il filtro di genere Jazz' }).click();
  await expect(page).not.toHaveURL(/genre=/);
  expect(Math.abs((await jump()) - top)).toBeLessThanOrEqual(1);
  await checkA11y(page);
});
