import type { Locator, Page } from '@playwright/test';
import type { Audiobook } from '../src/lib/audiobooks/types';
import { newUser, mute } from './accounts';
import { checkA11y, expect, test } from './fixtures';
import { hold } from './long-lists';

test.use({ locale: 'it-IT', viewport: { width: 1440, height: 900 } });
const titles = (slot: Locator) => slot.locator('a[href*="/audiobooks/"]:not([aria-hidden])');
const headers = { 'sec-fetch-site': 'same-origin' };
const grid = (page: Page) => page.getByRole('list', { name: 'Audiolibri' });
const filters = (page: Page) => page.getByRole('group', { name: 'Filtra per stato' });
const index = (page: Page) => page.getByRole('navigation', { name: 'Indice alfabetico' });

async function library(page: Page) {
  const response = await page.request.get('/api/audiobooks');
  return (await response.json()).items as Audiobook[];
}

async function start(page: Page, browser: string, role: 'user' | 'listener' = 'user') {
  await newUser(page, 'books-list', role);
  await mute(page, browser === 'firefox');
  await expect.poll(async () => (await library(page)).length).toBe(3);
  const items = await library(page);
  const book = items.find((b) => b.title === 'The Lighthouse')!;
  const progress = await page.request.put('/api/audiobooks/' + book.id + '/progress', {
    headers,
    data: { position_ms: 5200 }
  });
  expect(progress.ok()).toBe(true);
  return items;
}

test('library totals, order, portrait covers, status and history', async ({
  page,
  browserName
}) => {
  await start(page, browserName);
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
  await start(page, browserName);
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
  await start(page, browserName);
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
  await start(page, browserName);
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
  const books = await start(page, browserName);
  const crossing = books.find((book) => book.title === 'Crossing')!;
  expect(
    (
      await page.request.put('/api/audiobooks/' + crossing.id + '/progress', {
        headers,
        data: { position_ms: crossing.duration_ms }
      })
    ).ok()
  ).toBe(true);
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

async function openMenu(page: Page, title: string) {
  const card = grid(page).getByRole('article').filter({ hasText: title });
  await card.getByRole('link', { name: title, exact: true }).focus();
  const button = card.getByRole('button', { name: 'Altre azioni per ' + title });
  await button.click();
  await expect(page.getByRole('menu', { name: 'Azioni per ' + title })).toBeVisible();
  return button;
}

test('the card and row menus change listening status and preserve keyboard focus', async ({
  page,
  browserName
}) => {
  const items = await start(page, browserName);
  await page.goto('/audiobooks');
  const title = 'The Lighthouse';
  const trigger = await openMenu(page, title);
  // Measure the whole item, including the padding around its 44 px content.
  await expect(page.getByRole('menuitem').first()).toHaveJSProperty('offsetHeight', 56);
  await checkA11y(page);
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
  await trigger.press('Enter');
  await page.getByRole('menuitem', { name: 'Segna come finito' }).click();
  await expect(filters(page).getByRole('button', { name: /Finiti\s*1/ })).toBeVisible();
  await expect(grid(page).locator('.finished')).toHaveText('Finito');
  await openMenu(page, title);
  await page.getByRole('menuitem', { name: 'Segna come da iniziare' }).click();
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
  await grid(page)
    .getByRole('button', { name: 'Inizia ' + title })
    .click();
  await expect(grid(page).getByRole('button', { name: 'Metti in pausa ' + title })).toBeVisible();
  await page.getByRole('button', { name: 'Vista a elenco' }).click();
  await page.getByRole('table').getByRole('link', { name: title }).click({ button: 'right' });
  const id = items.find((b) => b.title === title)!.id;
  const cleared = page.waitForResponse(
    (r) => r.request().method() === 'DELETE' && r.url().endsWith('/audiobooks/' + id + '/progress')
  );
  await page.getByRole('menuitem', { name: "Azzera l'avanzamento" }).click();
  expect((await cleared).status()).toBe(204);
  await expect(page.locator('.topbar')).not.toContainText(title);
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
  await page.reload();
  await expect(filters(page).getByRole('button', { name: /Da iniziare\s*3/ })).toBeVisible();
});

async function twoInProgress(page: Page, browser: string, view: 'grid' | 'list') {
  const books = await start(page, browser);
  const id = books.find((book) => book.title === 'Crossing')!.id;
  const response = await page.request.put('/api/audiobooks/' + id + '/progress', {
    headers,
    data: { position_ms: 1000 }
  });
  expect(response.ok()).toBe(true);
  await page.goto('/audiobooks?view=' + view);
  const main = page.getByRole('main');
  return [main.locator('[data-index="0"]'), main.locator('[data-index="1"]')] as const;
}

for (const control of ['grid menu', 'list title', 'list play button']) {
  test(`focus follows a finished book to its new position from the ${control}`, async ({
    page,
    browserName
  }) => {
    const view = control === 'grid menu' ? 'grid' : 'list';
    const [first, second] = await twoInProgress(page, browserName, view);
    const link = titles(first);
    const title = await link.innerText();
    await link.focus();
    const name = 'Altre azioni per ' + title;
    if (view === 'grid') await first.getByRole('button', { name }).press('Enter');
    else {
      if (control === 'list play button') {
        await page.keyboard.press('Tab');
        await expect(first.getByRole('link', { name: 'Ada North' })).toBeFocused();
        await page.keyboard.press('Tab');
        await expect(first.getByRole('button')).toBeFocused();
      }
      await page.keyboard.press('Shift+F10');
    }
    await page.getByRole('menuitem', { name: 'Segna come finito' }).press('Enter');
    await expect(titles(second)).toHaveText(title);
    if (view === 'grid') await expect(second.getByRole('button', { name })).toBeFocused();
    else {
      await expect(second.getByRole('button')).toHaveCount(1);
      await expect(
        control === 'list play button'
          ? second.getByRole('button')
          : second.getByRole('link', { name: title, exact: true })
      ).toBeFocused();
    }
  });
}

test('focus follows the next card when the grid reorders after ArrowRight', async ({
  page,
  browserName
}) => {
  const [first, second] = await twoInProgress(page, browserName, 'grid');
  const next = await titles(second).innerText();
  const trigger = await openMenu(page, await titles(first).innerText());
  // The PUT response updates the cached order before the catalogue GET completes.
  const url = '**/api/audiobooks/*/progress';
  const release = await hold(page, url);
  const saving = page.waitForRequest(url);
  await page.getByRole('menuitem', { name: 'Segna come finito' }).press('Enter');
  await saving;
  await expect(trigger).toBeFocused();
  await page.keyboard.press('ArrowRight');
  await expect(second.getByRole('button', { name: 'Riprendi ' + next })).toBeFocused();
  release();
  await expect(titles(first)).toHaveText(next);
  await expect(first.getByRole('button', { name: 'Riprendi ' + next })).toBeFocused();
});

for (const destination of ['another card', 'another menu']) {
  test(`a delayed catalogue refresh leaves focus on ${destination}`, async ({
    page,
    browserName
  }) => {
    await start(page, browserName);
    await page.goto('/audiobooks?sort=title');
    await openMenu(page, 'The Lighthouse');
    const url = '**/api/audiobooks?*';
    const release = await hold(page, url);
    const refreshing = page.waitForRequest(url);
    await page.getByRole('menuitem', { name: "Azzera l'avanzamento" }).press('Enter');
    await refreshing;
    await expect(page.getByRole('menu')).toHaveCount(0);
    const other = grid(page).getByRole('link', { name: 'Crossing' });
    await other.focus();
    if (destination === 'another menu') await other.press('Shift+F10');
    const target = destination === 'another menu' ? page.getByRole('menuitem').first() : other;
    if (destination === 'another menu') await target.focus();
    await expect(target).toBeFocused();
    release();
    await expect(
      page.locator('.filters button').filter({ hasText: /Da iniziare\s*3/ })
    ).toBeVisible();
    await expect(target).toBeFocused();
  });
}

test('the primary menu action pauses the playing book and then offers resume', async ({
  page,
  browserName
}) => {
  await start(page, browserName);
  await page.goto('/audiobooks');
  const title = 'The Lighthouse';
  await grid(page)
    .getByRole('button', { name: 'Riprendi ' + title })
    .click();
  await expect(grid(page).getByRole('button', { name: 'Metti in pausa ' + title })).toBeVisible();
  await openMenu(page, title);
  await page.getByRole('menuitem', { name: 'Metti in pausa ' + title }).click();
  await expect(grid(page).getByRole('button', { name: 'Riprendi ' + title })).toBeVisible();
  await openMenu(page, title);
  await expect(page.getByRole('menuitem').first()).toHaveText('Riprendi');
});

test('the favorite persists and the download is an attachment', async ({ page, browserName }) => {
  const books = await start(page, browserName);
  const title = 'Crossing';
  const book = books.find((book) => book.title === title)!;
  await page.goto('/audiobooks');
  await grid(page).getByRole('link', { name: title }).focus();
  await page.getByRole('button', { name: 'Aggiungi ai preferiti ' + title }).click();
  await expect
    .poll(async () => (await library(page)).find((b) => b.id === book.id)?.favorite)
    .toBe(true);
  await page.reload();
  await grid(page).getByRole('link', { name: title }).focus();
  await expect(page.getByRole('button', { name: 'Togli dai preferiti ' + title })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await openMenu(page, title);
  const response = await page.request.get('/api/audiobooks/' + book.id + '/download');
  expect(response.headers()['content-disposition']).toContain(
    'attachment; filename="Ada North - Crossing.zip"'
  );
  const download = page.waitForEvent('download');
  await page.getByRole('menuitem', { name: 'Scarica' }).click();
  expect((await download).suggestedFilename()).toBe('Ada North - Crossing.zip');
});

test('a listener can reset progress but cannot download or add a favorite', async ({
  page,
  browserName
}) => {
  await start(page, browserName, 'listener');
  await page.goto('/audiobooks');
  await openMenu(page, 'The Lighthouse');
  await expect(page.getByRole('menuitem', { name: 'Scarica' })).toHaveCount(0);
  await expect(page.getByRole('menuitem', { name: "Azzera l'avanzamento" })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(grid(page).getByRole('button', { name: /preferiti/ })).toHaveCount(0);
  await checkA11y(page);
});
